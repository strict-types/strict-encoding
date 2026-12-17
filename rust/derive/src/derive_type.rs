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

use proc_macro2::TokenStream as TokenStream2;
use quote::ToTokens;
use syn::{Error, Result};

use crate::params::{DataInner, EnumKind, ParsedFields, ParsedVariant, StrictDerive, VariantTags};

impl StrictDerive {
    pub fn derive_type(&self) -> Result<TokenStream2> {
        self.reject_unsupported("StrictType")?;

        let trait_crate = &self.conf.strict_crate;
        let type_name = &self.name;
        let lib_name = &self.conf.lib;

        let strict_name = match self.conf.rename {
            Some(ref rename) => quote! {
                fn strict_name() -> ::core::option::Option<#trait_crate::TypeName> {
                    ::core::option::Option::Some(#trait_crate::tn!(#rename))
                }
            },
            None => TokenStream2::new(),
        };

        let impl_type = self.impl_trait(quote!(StrictType), quote! {
            const STRICT_LIB_NAME: &'static str = #lib_name;

            #strict_name
        });

        match &self.inner {
            DataInner::Struct(fields) => {
                let impl_product = match fields {
                    ParsedFields::Unit => TokenStream2::new(),
                    ParsedFields::Named(_) | ParsedFields::Unnamed(_) => {
                        self.impl_trait(quote!(StrictProduct), TokenStream2::new())
                    }
                };
                let impl_inner = match fields {
                    ParsedFields::Unit => TokenStream2::new(),
                    ParsedFields::Named(named_fields) => {
                        fields.validate_field_count(self.conf.span, "struct")?;
                        let names = named_fields
                            .iter()
                            .filter(|f| !f.attr.skip)
                            .map(|f| f.attr.field_name(&f.name));
                        self.impl_trait(quote!(StrictStruct), quote! {
                            const ALL_FIELDS: &'static [&'static str] = &[
                                #( #names ),*
                            ];
                        })
                    }
                    ParsedFields::Unnamed(_) => {
                        let field_count =
                            fields.validate_field_count(self.conf.span, "tuple struct")?;
                        self.impl_trait(quote!(StrictTuple), quote! {
                            const FIELD_COUNT: u8 = #field_count;
                        })
                    }
                };
                Ok(quote! {
                    #impl_type
                    #impl_product
                    #impl_inner
                })
            }
            DataInner::Enum {
                kind,
                attr: enum_attr,
                variants,
            } => {
                let Some(tags) = enum_attr.tags else {
                    return Err(Error::new(
                        self.conf.span,
                        "`strict_type` requires the `tags` argument for enum types",
                    ));
                };
                if *kind == EnumKind::Primitive && tags != VariantTags::Repr {
                    return Err(Error::new(
                        self.conf.span,
                        "primitive enum types must always use `tags = repr`",
                    ));
                }

                let (impl_generics, ty_generics, where_clause) = self.generics.split_for_impl();

                let impl_try_from_u8 = if enum_attr.try_from_u8 {
                    let variant_name = variants.iter().map(|var| &var.name);
                    quote! {
                        #[automatically_derived]
                        impl #impl_generics ::core::convert::TryFrom<u8> for #type_name #ty_generics #where_clause {
                            type Error = #trait_crate::VariantError<u8>;
                            fn try_from(value: u8) -> ::core::result::Result<Self, Self::Error> {
                                match value {
                                    #( x if x == Self::#variant_name as u8 => ::core::result::Result::Ok(Self::#variant_name), )*
                                    wrong => ::core::result::Result::Err(#trait_crate::VariantError::with::<Self>(wrong)),
                                }
                            }
                        }
                    }
                } else {
                    TokenStream2::new()
                };

                let impl_into_u8 = if enum_attr.into_u8 {
                    quote! {
                        #[automatically_derived]
                        impl #impl_generics ::core::convert::From<#type_name #ty_generics> for u8 #where_clause {
                            #[inline]
                            fn from(value: #type_name #ty_generics) -> u8 {
                                value as u8
                            }
                        }
                    }
                } else {
                    TokenStream2::new()
                };

                let sum_body = derive_sum_body(variants, tags)?;
                let impl_sum = self.impl_trait(quote!(StrictSum), sum_body);
                let impl_inner = match kind {
                    EnumKind::Primitive => self.impl_trait(quote!(StrictEnum), TokenStream2::new()),
                    EnumKind::Associated => {
                        self.impl_trait(quote!(StrictUnion), TokenStream2::new())
                    }
                };

                Ok(quote! {
                    #impl_type
                    #impl_into_u8
                    #impl_try_from_u8
                    #impl_sum
                    #impl_inner
                })
            }
            DataInner::Union | DataInner::Uninhabited => unreachable!(),
        }
    }
}

fn derive_sum_body(variants: &[ParsedVariant], tags: VariantTags) -> Result<TokenStream2> {
    if variants.len() > 256 {
        return Err(Error::new(
            proc_macro2::Span::call_site(),
            "enum cannot have more than 256 variants",
        ));
    }

    let mut orders = Vec::with_capacity(variants.len());
    let mut idents = Vec::with_capacity(variants.len());
    let mut renames = Vec::with_capacity(variants.len());

    for (index, variant) in variants.iter().enumerate() {
        let name = &variant.name;
        match &variant.fields {
            ParsedFields::Named(f) if !f.is_empty() => {
                variant.fields.validate_field_count(name.span(), "enum variant")?;
            }
            ParsedFields::Unnamed(f) if !f.is_empty() => {
                variant.fields.validate_field_count(name.span(), "enum variant")?;
            }
            _ => {}
        }
        let rename = variant.attr.variant_name(name);
        let tag = match (tags, &variant.attr.tag) {
            (_, Some(tag)) => tag.to_token_stream(),
            (VariantTags::Repr, None) => quote! { Self::#name },
            (VariantTags::Order, None) => quote! { #index },
            (VariantTags::Custom, None) => {
                return Err(Error::new_spanned(
                    name,
                    format!("tag is required for variant `{name}`"),
                ));
            }
        };
        orders.push(tag);
        renames.push(rename);
        idents.push(match variant.fields {
            ParsedFields::Unit => quote!(#name),
            ParsedFields::Named(_) => quote!(#name { .. }),
            ParsedFields::Unnamed(_) => quote!(#name(..)),
        });
    }

    Ok(quote! {
        const ALL_VARIANTS: &'static [(u8, &'static str)] = &[
            #( (#orders as u8, #renames) ),*
        ];

        fn variant_name(&self) -> &'static str {
            match self {
                #( Self::#idents => #renames, )*
            }
        }
    })
}
