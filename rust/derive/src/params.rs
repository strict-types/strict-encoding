// Derivation macro library for strict encoding.
//
// SPDX-License-Identifier: Apache-2.0
//
// Designed in 2019-2025 by Dr Maxim Orlovsky <orlovsky@ubideco.org>
// Written in 2024-2025 by Dr Maxim Orlovsky <orlovsky@ubideco.org>
//
// Copyright (C) 2019-2022 LNP/BP Standards Association.
// Copyright (C) 2022-2025 Laboratories for Ubiquitous Deterministic Computing (UBIDECO),
//                         Institute for Distributed and Cognitive Systems (InDCS), Switzerland.
// Copyright (C) 2019-2025 Dr Maxim Orlovsky.
// All rights under the above copyrights are reserved.
//
// Licensed under the Apache License, Version 2.0 (the "License"); you may not use this file except
// in compliance with the License. You may obtain a copy of the License at
//
//        http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software distributed under the License
// is distributed on an "AS IS" BASIS, WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express
// or implied. See the License for the specific language governing permissions and limitations under
// the License.

use std::cell::OnceCell;
use std::collections::BTreeSet;

use amplify_syn::{collect_all, ArgValueReq, AttrReq, ParametrizedAttr, Value, ValueClass};
use proc_macro2::{Ident, Span, TokenStream as TokenStream2};
use syn::spanned::Spanned;
use syn::{
    parse_quote, Attribute, Data, DeriveInput, Error, Field, Fields, GenericArgument, Generics,
    Lit, Path, PathArguments, Result, Type,
};

const ATTR_TYPE: &str = "strict_type";
const ATTR_ENCODING: &str = "strict_encoding";
const ATTR_CRATE: &str = "crate";
const ATTR_LIB: &str = "lib";
const ATTR_RENAME: &str = "rename";
const ATTR_DUMB: &str = "dumb";
const ATTR_TAGS: &str = "tags";
const ATTR_TAGS_ORDER: &str = "order";
const ATTR_TAGS_REPR: &str = "repr";
const ATTR_TAGS_CUSTOM: &str = "custom";
const ATTR_TAG: &str = "tag";
const ATTR_SKIP: &str = "skip";
const ATTR_INTO_U8: &str = "into_u8";
const ATTR_TRY_FROM_U8: &str = "try_from_u8";
const ATTR_MAX_LEN: &str = "max_len";

fn struct_container_rules(attr_name: &'static str) -> AttrReq {
    AttrReq::new(attr_name)
        .arg(ATTR_CRATE, ArgValueReq::Optional(ValueClass::Path))
        .arg(ATTR_LIB, ArgValueReq::required(ValueClass::Any))
        .arg(ATTR_RENAME, ArgValueReq::required(ValueClass::Str))
        .arg(ATTR_DUMB, ArgValueReq::required(ValueClass::Any))
        .arg(ATTR_MAX_LEN, ArgValueReq::required(ValueClass::Any))
}

fn enum_container_rules(attr_name: &'static str) -> AttrReq {
    struct_container_rules(attr_name)
        .arg(ATTR_TAGS, ArgValueReq::required(ValueClass::Ident))
        .arg(ATTR_TRY_FROM_U8, ArgValueReq::Prohibited)
        .arg(ATTR_INTO_U8, ArgValueReq::Prohibited)
}

fn named_field_rules(attr_name: &'static str) -> AttrReq {
    AttrReq::new(attr_name)
        .arg(ATTR_DUMB, ArgValueReq::required(ValueClass::Any))
        .arg(ATTR_RENAME, ArgValueReq::required(ValueClass::Str))
        .arg(ATTR_SKIP, ArgValueReq::Prohibited)
}

fn unnamed_field_rules(attr_name: &'static str) -> AttrReq {
    AttrReq::new(attr_name)
        .arg(ATTR_DUMB, ArgValueReq::required(ValueClass::Any))
        .arg(ATTR_SKIP, ArgValueReq::Prohibited)
}

fn variant_rules(attr_name: &'static str) -> AttrReq {
    AttrReq::new(attr_name)
        .arg(ATTR_RENAME, ArgValueReq::required(ValueClass::Str))
        .arg(ATTR_TAG, ArgValueReq::required(ValueClass::Int))
        .arg(ATTR_DUMB, ArgValueReq::Prohibited)
}

struct RulePair {
    strict_type: OnceCell<AttrReq>,
    strict_encoding: OnceCell<AttrReq>,
}

impl RulePair {
    /// Creates an uninitialized pair of lazy attribute-validation rule sets.
    const fn new() -> Self {
        Self {
            strict_type: OnceCell::new(),
            strict_encoding: OnceCell::new(),
        }
    }

    /// Parses and merges all `#[strict_type(...)]` and `#[strict_encoding(...)]` attributes on an
    /// item, variant, or field using cached `AttrReq` schemas.
    fn merge(
        &self,
        attrs: &[Attribute],
        init: fn(&'static str) -> AttrReq,
    ) -> Result<(Option<ParametrizedAttr>, Option<ParametrizedAttr>)> {
        let st = if attrs.iter().any(|attr| attr.path().is_ident(ATTR_TYPE)) {
            Some(self.strict_type.get_or_init(|| init(ATTR_TYPE)).merged(attrs)?)
        } else {
            None
        };
        let se = if attrs.iter().any(|attr| attr.path().is_ident(ATTR_ENCODING)) {
            Some(self.strict_encoding.get_or_init(|| init(ATTR_ENCODING)).merged(attrs)?)
        } else {
            None
        };
        Ok((st, se))
    }
}

thread_local! {
    static STRUCT_RULES: RulePair = const { RulePair::new() };
    static ENUM_RULES: RulePair = const { RulePair::new() };
    static NAMED_FIELD_RULES: RulePair = const { RulePair::new() };
    static UNNAMED_FIELD_RULES: RulePair = const { RulePair::new() };
    static VARIANT_RULES: RulePair = const { RulePair::new() };
}

fn merge_struct_attrs(
    attrs: &[Attribute],
) -> Result<(Option<ParametrizedAttr>, Option<ParametrizedAttr>)> {
    STRUCT_RULES.with(|pair| pair.merge(attrs, struct_container_rules))
}

fn merge_enum_attrs(
    attrs: &[Attribute],
) -> Result<(Option<ParametrizedAttr>, Option<ParametrizedAttr>)> {
    ENUM_RULES.with(|pair| pair.merge(attrs, enum_container_rules))
}

fn merge_field_attrs(
    named: bool,
    attrs: &[Attribute],
) -> Result<(Option<ParametrizedAttr>, Option<ParametrizedAttr>)> {
    if named {
        NAMED_FIELD_RULES.with(|pair| pair.merge(attrs, named_field_rules))
    } else {
        UNNAMED_FIELD_RULES.with(|pair| pair.merge(attrs, unnamed_field_rules))
    }
}

fn merge_variant_attrs(
    attrs: &[Attribute],
) -> Result<(Option<ParametrizedAttr>, Option<ParametrizedAttr>)> {
    VARIANT_RULES.with(|pair| pair.merge(attrs, variant_rules))
}

#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum EnumKind {
    Primitive,
    Associated,
}

#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum VariantTags {
    Repr,
    Order,
    Custom,
}

pub struct ContainerAttr {
    pub span: Span,
    pub strict_crate: Path,
    pub type_name: String,
    pub max_len: Option<TokenStream2>,
}

pub struct EnumAttr {
    pub tags: Option<VariantTags>,
}

#[derive(Default)]
pub struct FieldAttr {
    pub skip: bool,
}

#[derive(Default)]
pub struct VariantAttr {
    pub tag: Option<(Span, u8)>,
}

pub struct NamedFieldInfo {
    pub name: Ident,
    pub ty: Type,
    pub attr: FieldAttr,
}

pub struct UnnamedFieldInfo {
    pub ty: Type,
    pub attr: FieldAttr,
}

pub enum ParsedFields {
    Unit,
    Named(Vec<NamedFieldInfo>),
    Unnamed(Vec<UnnamedFieldInfo>),
}

impl ParsedFields {
    /// Verifies that a struct or non-unit enum variant contains between `1` and `255` non-skipped
    /// fields.
    pub fn validate_field_count(&self, span: Span, kind: &str) -> Result<u8> {
        let count = match self {
            ParsedFields::Unit => 0,
            ParsedFields::Named(fields) => fields.iter().filter(|f| !f.attr.skip).count(),
            ParsedFields::Unnamed(fields) => fields.iter().filter(|f| !f.attr.skip).count(),
        };
        if count == 0 {
            return Err(Error::new(
                span,
                format!("{kind} must contain at least one non-skipped field"),
            ));
        }
        u8::try_from(count).map_err(|_| {
            Error::new(span, format!("{kind} cannot contain more than 255 non-skipped fields"))
        })
    }
}

pub struct ParsedVariant {
    pub name: Ident,
    pub attr: VariantAttr,
    pub fields: ParsedFields,
}

pub enum DataInner {
    Struct(ParsedFields),
    Enum {
        kind: EnumKind,
        attr: EnumAttr,
        variants: Vec<ParsedVariant>,
    },
    Union,
    Uninhabited,
}

pub enum ResolvedEnum<'a> {
    Primitive {
        variants: &'a [ParsedVariant],
        const_check: TokenStream2,
    },
    Associated {
        variants: Vec<(&'a ParsedVariant, u8)>,
    },
}

fn parse_u8_tag_from_attr(attr: &ParametrizedAttr) -> Result<Option<(Span, u8)>> {
    match attr.value(ATTR_TAG) {
        Some(Value::Lit(Lit::Int(lit))) => {
            let suffix = lit.suffix();
            if !suffix.is_empty() && suffix != "u8" {
                return Err(Error::new(
                    lit.span(),
                    format!("variant `tag` integer literal `{lit}` must have type `u8`"),
                ));
            }
            let val = lit.base10_parse::<u8>().map_err(|_| {
                Error::new(
                    lit.span(),
                    format!("variant `tag` value `{lit}` must fit in `u8` (0..=255)"),
                )
            })?;
            Ok(Some((lit.span(), val)))
        }
        _ => Ok(None),
    }
}

fn parse_tags_from_attr(attr: &ParametrizedAttr) -> Result<Option<VariantTags>> {
    let Some(val) = attr.value(ATTR_TAGS) else {
        return Ok(None);
    };
    match val.as_ident() {
        Some(id) if id == ATTR_TAGS_REPR => Ok(Some(VariantTags::Repr)),
        Some(id) if id == ATTR_TAGS_ORDER => Ok(Some(VariantTags::Order)),
        Some(id) if id == ATTR_TAGS_CUSTOM => Ok(Some(VariantTags::Custom)),
        _ => Err(val.error(format!(
            "invalid enum strict encoding value for `tags` attribute `{}`; only `repr`, `order` \
             or `custom` are allowed",
            quote!(#val)
        ))),
    }
}

impl FieldAttr {
    /// Extracts field-level `skip` configuration from `#[strict_type]` and `#[strict_encoding]`.
    pub fn read(attrs: &[Attribute], named: bool) -> Result<Self> {
        let (st, se) = merge_field_attrs(named, attrs)?;
        let skip = st.as_ref().is_some_and(|a| a.has(ATTR_SKIP))
            || se.as_ref().is_some_and(|a| a.has(ATTR_SKIP));
        Ok(FieldAttr { skip })
    }
}

impl VariantAttr {
    /// Extracts an optional `u8` variant `tag` from `#[strict_type]` or `#[strict_encoding]`,
    /// rejecting duplicate `tag` specifications across both attributes.
    pub fn read(attrs: &[Attribute]) -> Result<Self> {
        let (st, se) = merge_variant_attrs(attrs)?;
        let st_tag = st.as_ref().map(parse_u8_tag_from_attr).transpose()?.flatten();
        let se_tag = se.as_ref().map(parse_u8_tag_from_attr).transpose()?.flatten();
        let tag = match (st_tag, se_tag) {
            (Some(_), Some((span, _))) => {
                return Err(Error::new(
                    span,
                    "duplicate `tag` argument across `#[strict_type]` and `#[strict_encoding]`",
                ));
            }
            (None, Some(tag)) | (Some(tag), None) => Some(tag),
            (None, None) => None,
        };
        Ok(VariantAttr { tag })
    }
}

fn parse_fields(fields: Fields) -> Result<ParsedFields> {
    match fields {
        Fields::Unit => Ok(ParsedFields::Unit),
        Fields::Named(named) => {
            let items = collect_all(named.named.into_iter().map(
                |Field {
                     attrs, ident, ty, ..
                 }| {
                    let attr = FieldAttr::read(&attrs, true)?;
                    Ok(NamedFieldInfo {
                        name: ident.expect("named field always has an ident"),
                        ty,
                        attr,
                    })
                },
            ))?;
            Ok(ParsedFields::Named(items))
        }
        Fields::Unnamed(unnamed) => {
            let items =
                collect_all(unnamed.unnamed.into_iter().map(|Field { attrs, ty, .. }| {
                    let attr = FieldAttr::read(&attrs, false)?;
                    Ok(UnnamedFieldInfo { ty, attr })
                }))?;
            Ok(ParsedFields::Unnamed(items))
        }
    }
}

fn crate_from_attr(attr: &ParametrizedAttr) -> Option<Path> {
    attr.has(ATTR_CRATE).then(|| {
        attr.value(ATTR_CRATE)
            .and_then(Value::as_path)
            .cloned()
            .unwrap_or_else(|| parse_quote!(crate))
    })
}

fn rename_from_attr(attr: &ParametrizedAttr) -> Option<String> {
    match attr.value(ATTR_RENAME) {
        Some(Value::Lit(Lit::Str(s))) => Some(s.value()),
        _ => None,
    }
}

fn parse_max_len_from_attr(attr: &ParametrizedAttr) -> Result<Option<(Span, TokenStream2)>> {
    let Some(val) = attr.value(ATTR_MAX_LEN) else {
        return Ok(None);
    };
    let span = val.span();
    let tokens = match val {
        Value::Lit(Lit::Int(lit)) => {
            if lit.base10_digits().starts_with('-') {
                return Err(Error::new(lit.span(), "`max_len` cannot be negative"));
            }
            let suffix = lit.suffix();
            if !suffix.is_empty() && suffix != "usize" {
                return Err(Error::new(
                    lit.span(),
                    format!("`max_len` integer literal `{lit}` must have type `usize`"),
                ));
            }
            let parsed = lit.base10_parse::<u128>().map_err(|_| {
                Error::new(
                    lit.span(),
                    format!("`max_len` value `{lit}` is not a valid non-negative integer"),
                )
            })?;
            if parsed > u64::MAX as u128 {
                return Err(Error::new(
                    lit.span(),
                    format!("`max_len` value `{lit}` must not exceed `u64::MAX`"),
                ));
            }
            quote!(#lit)
        }
        Value::Lit(lit) => {
            return Err(Error::new(
                lit.span(),
                "invalid `max_len` literal; expected a `usize` integer literal, constant path, or \
                 const expression",
            ));
        }
        Value::Type(ty) => {
            if let Some(ident) = val.as_ident() {
                quote!(#ident)
            } else if matches!(ty, Type::Path(_)) {
                quote!({ #ty })
            } else {
                return Err(val.error(
                    "invalid `max_len` argument; expected a `usize` integer literal, constant \
                     path, or const expression",
                ));
            }
        }
        Value::Expr(expr) => match expr {
            syn::Expr::Unary(u) if matches!(u.op, syn::UnOp::Neg(_)) => {
                return Err(Error::new(span, "`max_len` cannot be negative"));
            }
            syn::Expr::Block(_) => quote!(#expr),
            _ => quote!({ #expr }),
        },
    };
    Ok(Some((span, tokens)))
}

fn extract_container_attr(
    st: Option<&ParametrizedAttr>,
    se: Option<&ParametrizedAttr>,
    item_ident: &Ident,
) -> Result<ContainerAttr> {
    let span = se.or(st).map(ParametrizedAttr::span).unwrap_or_else(|| item_ident.span());
    let strict_crate = se
        .and_then(crate_from_attr)
        .or_else(|| st.and_then(crate_from_attr))
        .unwrap_or_else(|| parse_quote!(strict_encoding));
    let type_name = se
        .and_then(rename_from_attr)
        .or_else(|| st.and_then(rename_from_attr))
        .unwrap_or_else(|| item_ident.to_string());
    let st_max_len = st.map(parse_max_len_from_attr).transpose()?.flatten();
    let se_max_len = se.map(parse_max_len_from_attr).transpose()?.flatten();
    let max_len = match (st_max_len, se_max_len) {
        (Some(_), Some((dup_span, _))) => {
            return Err(Error::new(
                dup_span,
                "duplicate `max_len` argument across `#[strict_type]` and `#[strict_encoding]`",
            ));
        }
        (None, Some((_, tokens))) | (Some((_, tokens)), None) => Some(tokens),
        (None, None) => None,
    };
    Ok(ContainerAttr {
        span,
        strict_crate,
        type_name,
        max_len,
    })
}

fn type_mentions_param(ty: &Type, type_params: &BTreeSet<Ident>) -> bool {
    match ty {
        Type::Path(tp) => {
            if let Some(ref qself) = tp.qself {
                if type_mentions_param(&qself.ty, type_params) {
                    return true;
                }
            } else if tp.path.leading_colon.is_none()
                && tp.path.segments.first().is_some_and(|seg| type_params.contains(&seg.ident))
            {
                return true;
            }
            tp.path.segments.iter().any(|seg| match &seg.arguments {
                PathArguments::AngleBracketed(args) => args.args.iter().any(|arg| match arg {
                    GenericArgument::Type(inner) => type_mentions_param(inner, type_params),
                    GenericArgument::AssocType(assoc) => {
                        type_mentions_param(&assoc.ty, type_params)
                    }
                    _ => false,
                }),
                _ => false,
            })
        }
        Type::Tuple(tup) => tup.elems.iter().any(|elem| type_mentions_param(elem, type_params)),
        Type::Array(arr) => type_mentions_param(&arr.elem, type_params),
        Type::Slice(sl) => type_mentions_param(&sl.elem, type_params),
        Type::Reference(r) => type_mentions_param(&r.elem, type_params),
        Type::Paren(p) => type_mentions_param(&p.elem, type_params),
        Type::Group(g) => type_mentions_param(&g.elem, type_params),
        _ => false,
    }
}

fn collect_bounds(
    ty: &Type,
    type_params: &BTreeSet<Ident>,
    skip_default_containers: bool,
    out_params: &mut BTreeSet<Ident>,
    out_assoc: &mut Vec<Type>,
) {
    match ty {
        Type::Path(tp) => {
            if tp.qself.is_none() {
                if tp.path.leading_colon.is_none() && tp.path.segments.len() == 1 {
                    let seg = &tp.path.segments[0];
                    if seg.arguments.is_empty() && type_params.contains(&seg.ident) {
                        out_params.insert(seg.ident.clone());
                        return;
                    }
                }
                if tp.path.leading_colon.is_none() && tp.path.segments.len() > 1 {
                    let first = &tp.path.segments[0];
                    if first.arguments.is_empty() && type_params.contains(&first.ident) {
                        out_assoc.push(ty.clone());
                        return;
                    }
                }
                let Some(last) = tp.path.segments.last() else {
                    return;
                };
                if last.ident == "PhantomData" {
                    return;
                }
                if skip_default_containers
                    && (last.ident == "Option"
                        || last.ident == "Vec"
                        || last.ident == "VecDeque"
                        || last.ident == "BTreeSet"
                        || last.ident == "BTreeMap"
                        || last.ident == "HeaplessVec"
                        || last.ident == "HeaplessDeque"
                        || last.ident == "Deque")
                {
                    return;
                }
                for seg in &tp.path.segments {
                    if let PathArguments::AngleBracketed(args) = &seg.arguments {
                        for arg in &args.args {
                            match arg {
                                GenericArgument::Type(arg_ty) => collect_bounds(
                                    arg_ty,
                                    type_params,
                                    skip_default_containers,
                                    out_params,
                                    out_assoc,
                                ),
                                GenericArgument::AssocType(assoc) => collect_bounds(
                                    &assoc.ty,
                                    type_params,
                                    skip_default_containers,
                                    out_params,
                                    out_assoc,
                                ),
                                _ => {}
                            }
                        }
                    }
                }
            } else if type_mentions_param(ty, type_params) {
                out_assoc.push(ty.clone());
            }
        }
        Type::Tuple(tup) => {
            for elem in &tup.elems {
                collect_bounds(elem, type_params, skip_default_containers, out_params, out_assoc);
            }
        }
        Type::Array(arr) => {
            collect_bounds(&arr.elem, type_params, skip_default_containers, out_params, out_assoc)
        }
        Type::Slice(sl) => {
            collect_bounds(&sl.elem, type_params, skip_default_containers, out_params, out_assoc)
        }
        Type::Reference(r) => {
            if skip_default_containers {
                if type_mentions_param(ty, type_params) {
                    out_assoc.push(ty.clone());
                }
            } else {
                collect_bounds(&r.elem, type_params, false, out_params, out_assoc);
            }
        }
        Type::Paren(p) => {
            collect_bounds(&p.elem, type_params, skip_default_containers, out_params, out_assoc)
        }
        Type::Group(g) => {
            collect_bounds(&g.elem, type_params, skip_default_containers, out_params, out_assoc)
        }
        _ => {}
    }
}

fn collect_parsed_fields_bounds(
    fields: &ParsedFields,
    is_decode: bool,
    type_params: &BTreeSet<Ident>,
    codec_params: &mut BTreeSet<Ident>,
    codec_assoc: &mut Vec<Type>,
    default_params: &mut BTreeSet<Ident>,
    default_assoc: &mut Vec<Type>,
) {
    match fields {
        ParsedFields::Unit => {}
        ParsedFields::Named(items) => {
            for f in items {
                if !f.attr.skip {
                    collect_bounds(&f.ty, type_params, false, codec_params, codec_assoc);
                } else if is_decode {
                    collect_bounds(&f.ty, type_params, true, default_params, default_assoc);
                }
            }
        }
        ParsedFields::Unnamed(items) => {
            for f in items {
                if !f.attr.skip {
                    collect_bounds(&f.ty, type_params, false, codec_params, codec_assoc);
                } else if is_decode {
                    collect_bounds(&f.ty, type_params, true, default_params, default_assoc);
                }
            }
        }
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum BoundMode {
    Encode,
    Decode,
    Serialize,
    Deserialize,
}

pub struct StrictDerive {
    pub name: Ident,
    pub generics: Generics,
    pub inner: DataInner,
    pub conf: ContainerAttr,
}

impl StrictDerive {
    /// Infers `where`-clause trait bounds (`StrictEncode`, `StrictDecode`, and `Default` for
    /// skipped fields) on generic type parameters and associated types referenced by fields.
    pub fn prepare_generics(&self, mode: BoundMode) -> Generics {
        let trait_crate = &self.conf.strict_crate;
        let is_decode = matches!(mode, BoundMode::Decode | BoundMode::Deserialize);
        let mut generics = self.generics.clone();
        let type_params: BTreeSet<Ident> =
            generics.type_params().map(|tp| tp.ident.clone()).collect();
        if !type_params.is_empty() {
            let mut codec_params = BTreeSet::new();
            let mut codec_assoc = Vec::new();
            let mut default_params = BTreeSet::new();
            let mut default_assoc = Vec::new();
            match &self.inner {
                DataInner::Struct(fields) => collect_parsed_fields_bounds(
                    fields,
                    is_decode,
                    &type_params,
                    &mut codec_params,
                    &mut codec_assoc,
                    &mut default_params,
                    &mut default_assoc,
                ),
                DataInner::Enum { variants, .. } => {
                    for var in variants {
                        collect_parsed_fields_bounds(
                            &var.fields,
                            is_decode,
                            &type_params,
                            &mut codec_params,
                            &mut codec_assoc,
                            &mut default_params,
                            &mut default_assoc,
                        );
                    }
                }
                DataInner::Union | DataInner::Uninhabited => {}
            }
            if !codec_params.is_empty()
                || !codec_assoc.is_empty()
                || !default_params.is_empty()
                || !default_assoc.is_empty()
            {
                let codec_bound = match mode {
                    BoundMode::Encode | BoundMode::Serialize => quote!(#trait_crate::StrictEncode),
                    BoundMode::Decode => quote!(#trait_crate::StrictDecode),
                    BoundMode::Deserialize => {
                        quote!(#trait_crate::StrictEncode + #trait_crate::StrictDecode)
                    }
                };
                let where_clause = generics.make_where_clause();
                for param in codec_params {
                    where_clause.predicates.push(parse_quote!(#param: #codec_bound));
                }
                let mut seen_codec_assoc = BTreeSet::new();
                for assoc_ty in codec_assoc {
                    if seen_codec_assoc.insert(quote!(#assoc_ty).to_string()) {
                        where_clause.predicates.push(parse_quote!(#assoc_ty: #codec_bound));
                    }
                }
                for param in default_params {
                    where_clause.predicates.push(parse_quote!(#param: ::core::default::Default));
                }
                let mut seen_default_assoc = BTreeSet::new();
                for assoc_ty in default_assoc {
                    if seen_default_assoc.insert(quote!(#assoc_ty).to_string()) {
                        where_clause
                            .predicates
                            .push(parse_quote!(#assoc_ty: ::core::default::Default));
                    }
                }
            }
        }
        generics
    }

    /// Wraps `body` in an `#[automatically_derived] impl` block for `trait_name` with inferred
    /// generic bounds.
    pub fn impl_trait(
        &self,
        trait_name: TokenStream2,
        mode: BoundMode,
        body: TokenStream2,
    ) -> TokenStream2 {
        let trait_crate = &self.conf.strict_crate;
        let ident_name = &self.name;
        let generics = self.prepare_generics(mode);
        let (impl_generics, ty_generics, where_clause) = generics.split_for_impl();
        quote! {
            #[automatically_derived]
            impl #impl_generics #trait_crate::#trait_name for #ident_name #ty_generics #where_clause {
                #body
            }
        }
    }

    /// Rejects C-style `union`s and uninhabited (`0`-variant) enums with a compile-time error.
    pub fn reject_unsupported(&self, trait_name: &str) -> Result<()> {
        match self.inner {
            DataInner::Union => Err(Error::new(
                Span::call_site(),
                format!("deriving `{trait_name}` is not supported in unions"),
            )),
            DataInner::Uninhabited => Err(Error::new(
                Span::call_site(),
                format!("deriving `{trait_name}` is not supported for uninhabited enums"),
            )),
            _ => Ok(()),
        }
    }

    /// Validates enum variant counts, `tags` mode (`repr`, `order`, or `custom`), and non-skipped
    /// field counts, resolving wire tags or compile-time discriminant checks.
    pub fn resolve_enum<'a>(
        &'a self,
        kind: EnumKind,
        attr: &EnumAttr,
        variants: &'a [ParsedVariant],
    ) -> Result<ResolvedEnum<'a>> {
        if variants.len() > 256 {
            return Err(Error::new(self.conf.span, "enum cannot have more than 256 variants"));
        }
        let Some(tags) = attr.tags else {
            return Err(Error::new(
                self.conf.span,
                "`strict_type` requires the `tags` argument for enum types",
            ));
        };

        let len = variants.len();
        match kind {
            EnumKind::Primitive => {
                if tags != VariantTags::Repr {
                    return Err(Error::new(
                        self.conf.span,
                        "primitive enum types must always use `tags = repr`",
                    ));
                }
                for var in variants {
                    if let Some((span, _)) = var.attr.tag {
                        return Err(Error::new(
                            span,
                            "variant `tag` attribute is not allowed on primitive enums with `tags \
                             = repr`; specify enum discriminant `= ...` instead",
                        ));
                    }
                }
                let var_names = variants.iter().map(|v| &v.name);
                let const_check = if self.generics.params.is_empty() {
                    let ident_name = &self.name;
                    quote! {
                        const _: () = {
                            let raw: [u128; #len] = [ #( #ident_name::#var_names as u128 ),* ];
                            let mut i = 0;
                            while i < #len {
                                ::core::assert!(
                                    raw[i] <= u8::MAX as u128,
                                    "enum variant discriminant exceeds u8 range (0..=255)"
                                );
                                let mut j = i + 1;
                                while j < #len {
                                    ::core::assert!(raw[i] != raw[j], "duplicate u8 variant tag in strict enum");
                                    j += 1;
                                }
                                i += 1;
                            }
                        };
                    }
                } else {
                    quote! {
                        const {
                            let raw: [u128; #len] = [ #( Self::#var_names as u128 ),* ];
                            let mut i = 0;
                            while i < #len {
                                ::core::assert!(
                                    raw[i] <= u8::MAX as u128,
                                    "enum variant discriminant exceeds u8 range (0..=255)"
                                );
                                let mut j = i + 1;
                                while j < #len {
                                    ::core::assert!(raw[i] != raw[j], "duplicate u8 variant tag in strict enum");
                                    j += 1;
                                }
                                i += 1;
                            }
                        }
                    }
                };
                Ok(ResolvedEnum::Primitive {
                    variants,
                    const_check,
                })
            }
            EnumKind::Associated => {
                for var in variants {
                    match &var.fields {
                        ParsedFields::Unit => {}
                        ParsedFields::Named(_) | ParsedFields::Unnamed(_) => {
                            var.fields.validate_field_count(var.name.span(), "enum variant")?;
                        }
                    }
                }

                if tags == VariantTags::Repr {
                    return Err(Error::new(
                        self.conf.span,
                        "associated enum types cannot use `tags = repr`; use `tags = order` or \
                         `tags = custom`",
                    ));
                }

                let mut resolved = Vec::with_capacity(len);
                let mut seen: [Option<&Ident>; 256] = [None; 256];

                for (index, var) in variants.iter().enumerate() {
                    let (tag_span, tag_val) = match (tags, var.attr.tag) {
                        (_, Some((span, val))) => (span, val),
                        (VariantTags::Order, None) => (var.name.span(), index as u8),
                        (VariantTags::Custom, None) => {
                            return Err(Error::new_spanned(
                                &var.name,
                                format!("tag is required for variant `{}`", var.name),
                            ));
                        }
                        (VariantTags::Repr, None) => unreachable!(),
                    };

                    if let Some(prev) = seen[tag_val as usize] {
                        return Err(Error::new(
                            tag_span,
                            format!(
                                "duplicate variant tag `{tag_val}` for variant `{}` (already used \
                                 by `{prev}`)",
                                var.name
                            ),
                        ));
                    }
                    seen[tag_val as usize] = Some(&var.name);
                    resolved.push((var, tag_val));
                }

                Ok(ResolvedEnum::Associated { variants: resolved })
            }
        }
    }
}

impl TryFrom<DeriveInput> for StrictDerive {
    type Error = Error;

    fn try_from(input: DeriveInput) -> Result<Self> {
        let DeriveInput {
            attrs,
            ident,
            generics,
            data,
            ..
        } = input;

        match data {
            Data::Struct(data) => {
                let (st, se) = merge_struct_attrs(&attrs)?;
                let conf = extract_container_attr(st.as_ref(), se.as_ref(), &ident)?;
                let fields = parse_fields(data.fields)?;
                Ok(Self {
                    name: ident,
                    generics,
                    inner: DataInner::Struct(fields),
                    conf,
                })
            }
            Data::Enum(data) if data.variants.is_empty() => {
                let (st, se) = merge_enum_attrs(&attrs)?;
                let conf = extract_container_attr(st.as_ref(), se.as_ref(), &ident)?;
                Ok(Self {
                    name: ident,
                    generics,
                    inner: DataInner::Uninhabited,
                    conf,
                })
            }
            Data::Enum(data) => {
                let kind = if data.variants.iter().all(|v| matches!(v.fields, Fields::Unit)) {
                    EnumKind::Primitive
                } else {
                    EnumKind::Associated
                };
                let (st, se) = merge_enum_attrs(&attrs)?;
                let conf = extract_container_attr(st.as_ref(), se.as_ref(), &ident)?;
                let st_tags = st.as_ref().map(parse_tags_from_attr).transpose()?.flatten();
                let se_tags = se.as_ref().map(parse_tags_from_attr).transpose()?.flatten();
                let tags = match (st_tags, se_tags) {
                    (Some(_), Some(_)) => {
                        return Err(Error::new(
                            conf.span,
                            "duplicate `tags` argument across `#[strict_type]` and \
                             `#[strict_encoding]`",
                        ));
                    }
                    (None, Some(tags)) | (Some(tags), None) => Some(tags),
                    (None, None) => None,
                };
                let enum_attr = EnumAttr { tags };
                let variants = collect_all(data.variants.into_iter().map(|var| {
                    let attr = VariantAttr::read(&var.attrs)?;
                    let fields = parse_fields(var.fields)?;
                    Ok(ParsedVariant {
                        name: var.ident,
                        attr,
                        fields,
                    })
                }))?;
                Ok(Self {
                    name: ident,
                    generics,
                    inner: DataInner::Enum {
                        kind,
                        attr: enum_attr,
                        variants,
                    },
                    conf,
                })
            }
            Data::Union(_) => {
                let (st, se) = merge_struct_attrs(&attrs)?;
                let conf = extract_container_attr(st.as_ref(), se.as_ref(), &ident)?;
                Ok(Self {
                    name: ident,
                    generics,
                    inner: DataInner::Union,
                    conf,
                })
            }
        }
    }
}
