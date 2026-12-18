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

use amplify_syn::{collect_all, ArgValueReq, AttrReq, ParametrizedAttr, Value, ValueClass};
use proc_macro2::{Ident, Span, TokenStream as TokenStream2};
use syn::{
    parse_quote, Attribute, Data, DeriveInput, Error, Field, Fields, Generics, Lit, Path, Result,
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

fn struct_container_rules(attr_name: &'static str) -> AttrReq {
    AttrReq::new(attr_name)
        .arg(ATTR_CRATE, ArgValueReq::Optional(ValueClass::Path))
        .arg(ATTR_LIB, ArgValueReq::required(ValueClass::Any))
        .arg(ATTR_RENAME, ArgValueReq::required(ValueClass::Str))
        .arg(ATTR_DUMB, ArgValueReq::required(ValueClass::Any))
        .arg(ATTR_TAGS, ArgValueReq::required(ValueClass::Ident))
}

fn enum_container_rules(attr_name: &'static str) -> AttrReq {
    struct_container_rules(attr_name)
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
    const fn new() -> Self {
        Self {
            strict_type: OnceCell::new(),
            strict_encoding: OnceCell::new(),
        }
    }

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
    pub attr: FieldAttr,
}

pub struct UnnamedFieldInfo {
    pub attr: FieldAttr,
}

pub enum ParsedFields {
    Unit,
    Named(Vec<NamedFieldInfo>),
    Unnamed(Vec<UnnamedFieldInfo>),
}

impl ParsedFields {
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
        const_check: TokenStream2,
    },
}

fn parse_u8_tag_from_attr(attr: &ParametrizedAttr) -> Result<Option<(Span, u8)>> {
    match attr.value(ATTR_TAG) {
        Some(Value::Lit(Lit::Int(lit))) => {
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
    pub fn read(attrs: &[Attribute], named: bool) -> Result<Self> {
        let (st, se) = merge_field_attrs(named, attrs)?;
        let skip = st.as_ref().is_some_and(|a| a.has(ATTR_SKIP))
            || se.as_ref().is_some_and(|a| a.has(ATTR_SKIP));
        Ok(FieldAttr { skip })
    }
}

impl VariantAttr {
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
                     attrs,
                     ident,
                     ty: _ty,
                     ..
                 }| {
                    let attr = FieldAttr::read(&attrs, true)?;
                    Ok(NamedFieldInfo {
                        name: ident.expect("named field always has an ident"),
                        attr,
                    })
                },
            ))?;
            Ok(ParsedFields::Named(items))
        }
        Fields::Unnamed(unnamed) => {
            let items = collect_all(unnamed.unnamed.into_iter().map(
                |Field { attrs, ty: _ty, .. }| {
                    let attr = FieldAttr::read(&attrs, false)?;
                    Ok(UnnamedFieldInfo { attr })
                },
            ))?;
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

fn extract_container_attr(
    st: Option<&ParametrizedAttr>,
    se: Option<&ParametrizedAttr>,
    item_ident: &Ident,
) -> ContainerAttr {
    let span = se.or(st).map(ParametrizedAttr::span).unwrap_or_else(|| item_ident.span());
    let strict_crate = se
        .and_then(crate_from_attr)
        .or_else(|| st.and_then(crate_from_attr))
        .unwrap_or_else(|| parse_quote!(strict_encoding));
    ContainerAttr { span, strict_crate }
}

pub struct StrictDerive {
    pub name: Ident,
    pub generics: Generics,
    pub inner: DataInner,
    pub conf: ContainerAttr,
}

impl StrictDerive {
    pub fn impl_trait(&self, trait_name: TokenStream2, body: TokenStream2) -> TokenStream2 {
        let trait_crate = &self.conf.strict_crate;
        let ident_name = &self.name;
        let (impl_generics, ty_generics, where_clause) = self.generics.split_for_impl();
        quote! {
            #[automatically_derived]
            impl #impl_generics #trait_crate::#trait_name for #ident_name #ty_generics #where_clause {
                #body
            }
        }
    }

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
                if tags == VariantTags::Repr {
                    return Err(Error::new(
                        self.conf.span,
                        "associated enum types cannot use `tags = repr`; use `tags = order` or \
                         `tags = custom`",
                    ));
                }

                let mut resolved = Vec::with_capacity(len);
                let mut tag_vals = Vec::with_capacity(len);
                let mut seen: [Option<&Ident>; 256] = [None; 256];

                for (index, var) in variants.iter().enumerate() {
                    match &var.fields {
                        ParsedFields::Named(f) if !f.is_empty() => {
                            var.fields.validate_field_count(var.name.span(), "enum variant")?;
                        }
                        ParsedFields::Unnamed(f) if !f.is_empty() => {
                            var.fields.validate_field_count(var.name.span(), "enum variant")?;
                        }
                        _ => {}
                    }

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
                    tag_vals.push(tag_val);
                    resolved.push((var, tag_val));
                }

                let const_check = quote! {
                    const _: () = {
                        let tags: [u8; #len] = [ #( #tag_vals ),* ];
                        let mut i = 0;
                        while i < #len {
                            let mut j = i + 1;
                            while j < #len {
                                ::core::assert!(tags[i] != tags[j], "duplicate u8 variant tag in strict union");
                                j += 1;
                            }
                            i += 1;
                        }
                    };
                };

                Ok(ResolvedEnum::Associated {
                    variants: resolved,
                    const_check,
                })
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
                let conf = extract_container_attr(st.as_ref(), se.as_ref(), &ident);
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
                let conf = extract_container_attr(st.as_ref(), se.as_ref(), &ident);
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
                let conf = extract_container_attr(st.as_ref(), se.as_ref(), &ident);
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
                let conf = extract_container_attr(st.as_ref(), se.as_ref(), &ident);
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
