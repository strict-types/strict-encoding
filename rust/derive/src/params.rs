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

use amplify_syn::{collect_all, ArgValueReq, AttrReq, Value, ValueClass};
use heck::ToLowerCamelCase;
use proc_macro2::{Ident, Span, TokenStream as TokenStream2};
use syn::ext::IdentExt;
use syn::{
    parse_quote, Attribute, Data, DeriveInput, Error, Field, Fields, Generics, Lit, LitInt, LitStr,
    Path, Result, Type,
};

const ATTR: &str = "strict_type";
const ATTR_CRATE: &str = "crate";
const ATTR_LIB: &str = "lib";
const ATTR_RENAME: &str = "rename";
const ATTR_WITH: &str = "with";
const ATTR_ENCODE_WITH: &str = "encode_with";
const ATTR_DECODE_WITH: &str = "decode_with";
const ATTR_DUMB: &str = "dumb";
const ATTR_TAGS: &str = "tags";
const ATTR_TAGS_ORDER: &str = "order";
const ATTR_TAGS_REPR: &str = "repr";
const ATTR_TAGS_CUSTOM: &str = "custom";
const ATTR_TAG: &str = "tag";
const ATTR_SKIP: &str = "skip";
const ATTR_INTO_U8: &str = "into_u8";
const ATTR_TRY_FROM_U8: &str = "try_from_u8";

fn base_container_rules() -> AttrReq {
    AttrReq::new(ATTR)
        .arg(ATTR_CRATE, ArgValueReq::required(ValueClass::Path))
        .mandatory(ATTR_LIB, ArgValueReq::required(ValueClass::Any))
        .arg(ATTR_RENAME, ArgValueReq::required(ValueClass::Str))
        .arg(ATTR_DUMB, ArgValueReq::required(ValueClass::Any))
        .arg(ATTR_WITH, ArgValueReq::required(ValueClass::Path))
        .arg(ATTR_ENCODE_WITH, ArgValueReq::required(ValueClass::Path))
        .arg(ATTR_DECODE_WITH, ArgValueReq::required(ValueClass::Path))
        .arg(ATTR_TAGS, ArgValueReq::required(ValueClass::Ident))
        .conflict(ATTR_WITH, &[ATTR_ENCODE_WITH, ATTR_DECODE_WITH])
}

thread_local! {
    static STRUCT_RULES: OnceCell<AttrReq> = const { OnceCell::new() };
    static PRIM_ENUM_RULES: OnceCell<AttrReq> = const { OnceCell::new() };
    static ASSOC_ENUM_RULES: OnceCell<AttrReq> = const { OnceCell::new() };
    static NAMED_FIELD_RULES: OnceCell<AttrReq> = const { OnceCell::new() };
    static UNNAMED_FIELD_RULES: OnceCell<AttrReq> = const { OnceCell::new() };
    static VARIANT_RULES: OnceCell<AttrReq> = const { OnceCell::new() };
}

fn merge_struct_attrs(attrs: &[Attribute]) -> Result<amplify_syn::ParametrizedAttr> {
    STRUCT_RULES.with(|cell| cell.get_or_init(base_container_rules).merged(attrs))
}

fn merge_enum_attrs(primitive: bool, attrs: &[Attribute]) -> Result<amplify_syn::ParametrizedAttr> {
    if primitive {
        PRIM_ENUM_RULES.with(|cell| {
            cell.get_or_init(|| {
                base_container_rules()
                    .arg(ATTR_TRY_FROM_U8, ArgValueReq::Prohibited)
                    .arg(ATTR_INTO_U8, ArgValueReq::Prohibited)
            })
            .merged(attrs)
        })
    } else {
        ASSOC_ENUM_RULES.with(|cell| cell.get_or_init(base_container_rules).merged(attrs))
    }
}

fn merge_field_attrs(named: bool, attrs: &[Attribute]) -> Result<amplify_syn::ParametrizedAttr> {
    if named {
        NAMED_FIELD_RULES.with(|cell| {
            cell.get_or_init(|| {
                AttrReq::new(ATTR)
                    .arg(ATTR_DUMB, ArgValueReq::required(ValueClass::Any))
                    .arg(ATTR_RENAME, ArgValueReq::required(ValueClass::Str))
                    .arg(ATTR_SKIP, ArgValueReq::Prohibited)
            })
            .merged(attrs)
        })
    } else {
        UNNAMED_FIELD_RULES.with(|cell| {
            cell.get_or_init(|| {
                AttrReq::new(ATTR)
                    .arg(ATTR_DUMB, ArgValueReq::required(ValueClass::Any))
                    .arg(ATTR_SKIP, ArgValueReq::Prohibited)
            })
            .merged(attrs)
        })
    }
}

fn merge_variant_attrs(attrs: &[Attribute]) -> Result<amplify_syn::ParametrizedAttr> {
    VARIANT_RULES.with(|cell| {
        cell.get_or_init(|| {
            AttrReq::new(ATTR)
                .arg(ATTR_RENAME, ArgValueReq::required(ValueClass::Str))
                .arg(ATTR_TAG, ArgValueReq::required(ValueClass::Int))
                .arg(ATTR_DUMB, ArgValueReq::Prohibited)
        })
        .merged(attrs)
    })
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
    pub lib: Value,
    pub rename: Option<LitStr>,
    pub dumb: Option<Value>,
    #[allow(dead_code)]
    pub encode_with: Option<Path>,
    #[allow(dead_code)]
    pub decode_with: Option<Path>,
}

pub struct EnumAttr {
    pub tags: Option<VariantTags>,
    pub try_from_u8: bool,
    pub into_u8: bool,
}

#[derive(Default)]
pub struct FieldAttr {
    pub dumb: Option<Value>,
    pub rename: Option<LitStr>,
    pub skip: bool,
}

#[derive(Default)]
pub struct VariantAttr {
    pub dumb: bool,
    pub rename: Option<LitStr>,
    pub tag: Option<LitInt>,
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

impl FieldAttr {
    pub fn read(attrs: &[Attribute], named: bool) -> Result<Self> {
        if !attrs.iter().any(|attr| attr.path().is_ident(ATTR)) {
            return Ok(Self::default());
        }
        let attr = merge_field_attrs(named, attrs)?;
        Ok(FieldAttr {
            dumb: attr.value(ATTR_DUMB).cloned(),
            rename: named.then(|| attr.str(ATTR_RENAME).cloned()).flatten(),
            skip: attr.has(ATTR_SKIP),
        })
    }

    pub fn field_name(&self, name: &Ident) -> LitStr {
        match self.rename {
            None => LitStr::new(&name.unraw().to_string().to_lower_camel_case(), name.span()),
            Some(ref name) => name.clone(),
        }
    }
}

impl VariantAttr {
    pub fn read(attrs: &[Attribute]) -> Result<Self> {
        if !attrs.iter().any(|attr| attr.path().is_ident(ATTR)) {
            return Ok(Self::default());
        }
        let attr = merge_variant_attrs(attrs)?;
        let tag = match attr.value(ATTR_TAG) {
            Some(Value::Lit(Lit::Int(lit))) => Some(lit.clone()),
            _ => None,
        };
        Ok(VariantAttr {
            dumb: attr.has(ATTR_DUMB),
            rename: attr.str(ATTR_RENAME).cloned(),
            tag,
        })
    }

    pub fn variant_name(&self, name: &Ident) -> LitStr {
        match self.rename {
            None => {
                let mut camel_case = name.unraw().to_string().to_lower_camel_case();
                if camel_case.chars().next().is_some_and(|first| !first.is_alphabetic()) {
                    camel_case.insert(0, '_');
                }
                LitStr::new(&camel_case, name.span())
            }
            Some(ref name) => name.clone(),
        }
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

fn extract_container_attr(
    params: amplify_syn::ParametrizedAttr,
    item_ident: &Ident,
) -> Result<(ContainerAttr, amplify_syn::ParametrizedAttr)> {
    let Some(lib) = params.value(ATTR_LIB).cloned() else {
        return Err(Error::new_spanned(
            item_ident,
            format!("`#[{ATTR}({ATTR_LIB} = ...)]` attribute is required"),
        ));
    };
    let strict_crate = params
        .value(ATTR_CRATE)
        .and_then(Value::as_path)
        .cloned()
        .unwrap_or_else(|| parse_quote!(strict_encoding));
    let with = params.value(ATTR_WITH).and_then(Value::as_path).cloned();
    let encode_with =
        params.value(ATTR_ENCODE_WITH).and_then(Value::as_path).cloned().or_else(|| with.clone());
    let decode_with = params.value(ATTR_DECODE_WITH).and_then(Value::as_path).cloned().or(with);
    let conf = ContainerAttr {
        span: params.span(),
        strict_crate,
        lib,
        rename: params.str(ATTR_RENAME).cloned(),
        dumb: params.value(ATTR_DUMB).cloned(),
        encode_with,
        decode_with,
    };
    Ok((conf, params))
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
                let (conf, _) = extract_container_attr(merge_struct_attrs(&attrs)?, &ident)?;
                let fields = parse_fields(data.fields)?;
                Ok(Self {
                    name: ident,
                    generics,
                    inner: DataInner::Struct(fields),
                    conf,
                })
            }
            Data::Enum(data) if data.variants.is_empty() => {
                let (conf, _) = extract_container_attr(merge_enum_attrs(true, &attrs)?, &ident)?;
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
                let primitive = kind == EnumKind::Primitive;
                let (conf, params) =
                    extract_container_attr(merge_enum_attrs(primitive, &attrs)?, &ident)?;
                let tags = match params.value(ATTR_TAGS) {
                    None => None,
                    Some(val) => match val.as_ident() {
                        Some(id) if id == ATTR_TAGS_REPR => Some(VariantTags::Repr),
                        Some(id) if id == ATTR_TAGS_ORDER => Some(VariantTags::Order),
                        Some(id) if id == ATTR_TAGS_CUSTOM => Some(VariantTags::Custom),
                        _ => {
                            return Err(val.error(format!(
                                "invalid enum strict encoding value for `tags` attribute `{}`; \
                                 only `repr`, `order` or `custom` are allowed",
                                quote!(#val)
                            )));
                        }
                    },
                };
                let enum_attr = EnumAttr {
                    tags,
                    try_from_u8: primitive && params.has(ATTR_TRY_FROM_U8),
                    into_u8: primitive && params.has(ATTR_INTO_U8),
                };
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
                let (conf, _) = extract_container_attr(merge_struct_attrs(&attrs)?, &ident)?;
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
