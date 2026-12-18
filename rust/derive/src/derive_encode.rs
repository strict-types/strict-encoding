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

use proc_macro2::{Ident, Span, TokenStream as TokenStream2};
use syn::{Error, Index, Result};

use crate::params::{DataInner, ParsedFields, ResolvedEnum, StrictDerive};

impl StrictDerive {
    pub fn derive_encode(&self) -> Result<TokenStream2> {
        self.reject_unsupported("StrictEncode")?;

        let crate_name = &self.conf.strict_crate;

        let body = match &self.inner {
            DataInner::Struct(ParsedFields::Unit) => {
                return Err(Error::new(
                    Span::call_site(),
                    "StrictEncode must not be derived on a unit types. Use just a unit type \
                     instead when encoding parent structure.",
                ));
            }
            DataInner::Struct(ref parsed @ ParsedFields::Named(ref fields)) => {
                parsed.validate_field_count(self.conf.span, "struct")?;
                let encoded_fields = fields.iter().filter(|f| !f.attr.skip).map(|f| &f.name);
                quote! {
                    fn strict_encode<W: #crate_name::WriteRaw>(
                        &self,
                        writer: W,
                    ) -> ::core::result::Result<W, #crate_name::IoError> {
                        #( let writer = #crate_name::StrictEncode::strict_encode(&self.#encoded_fields, writer)?; )*
                        ::core::result::Result::Ok(writer)
                    }
                }
            }
            DataInner::Struct(ref parsed @ ParsedFields::Unnamed(ref fields)) => {
                parsed.validate_field_count(self.conf.span, "tuple struct")?;
                let no = fields
                    .iter()
                    .enumerate()
                    .filter(|(_, field)| !field.attr.skip)
                    .map(|(index, _)| Index::from(index));
                quote! {
                    fn strict_encode<W: #crate_name::WriteRaw>(
                        &self,
                        writer: W,
                    ) -> ::core::result::Result<W, #crate_name::IoError> {
                        #( let writer = #crate_name::StrictEncode::strict_encode(&self.#no, writer)?; )*
                        ::core::result::Result::Ok(writer)
                    }
                }
            }
            DataInner::Enum {
                kind,
                attr,
                variants,
            } => match self.resolve_enum(*kind, attr, variants)? {
                ResolvedEnum::Primitive {
                    variants,
                    const_check,
                } => {
                    let var_name = variants.iter().map(|v| &v.name);
                    quote! {
                        fn strict_encode<W: #crate_name::WriteRaw>(
                            &self,
                            writer: W,
                        ) -> ::core::result::Result<W, #crate_name::IoError> {
                            #const_check
                            match self {
                                #( Self::#var_name => <u8 as #crate_name::StrictEncode>::strict_encode(&(Self::#var_name as u8), writer), )*
                            }
                        }
                    }
                }
                ResolvedEnum::Associated {
                    variants,
                    const_check,
                } => {
                    let mut arms = Vec::with_capacity(variants.len());
                    for (var, tag) in variants {
                        let var_name = &var.name;
                        let empty_pat = match &var.fields {
                            ParsedFields::Unit => Some(quote! { Self::#var_name }),
                            ParsedFields::Unnamed(fields) if fields.is_empty() => {
                                Some(quote! { Self::#var_name() })
                            }
                            ParsedFields::Named(fields) if fields.is_empty() => {
                                Some(quote! { Self::#var_name {} })
                            }
                            _ => None,
                        };
                        if let Some(pat) = empty_pat {
                            arms.push(quote! {
                                #pat => <u8 as #crate_name::StrictEncode>::strict_encode(&#tag, writer),
                            });
                            continue;
                        }
                        match &var.fields {
                            ParsedFields::Unit => unreachable!(),
                            ParsedFields::Unnamed(fields) => {
                                let mut field_pat = Vec::with_capacity(fields.len());
                                let mut field_idx = Vec::with_capacity(fields.len());
                                for (index, field) in fields.iter().enumerate() {
                                    if field.attr.skip {
                                        field_pat.push(quote! { _ });
                                    } else {
                                        let bind = Ident::new(
                                            &format!("__field_{index}"),
                                            Span::call_site(),
                                        );
                                        field_pat.push(quote! { #bind });
                                        field_idx.push(bind);
                                    }
                                }
                                arms.push(quote! {
                                    Self::#var_name( #( #field_pat ),* ) => {
                                        let writer = <u8 as #crate_name::StrictEncode>::strict_encode(&#tag, writer)?;
                                        #( let writer = #crate_name::StrictEncode::strict_encode(#field_idx, writer)?; )*
                                        ::core::result::Result::Ok(writer)
                                    }
                                });
                            }
                            ParsedFields::Named(fields) => {
                                let mut field_pats = Vec::with_capacity(fields.len());
                                let mut field_binds = Vec::with_capacity(fields.len());
                                let mut has_skipped = false;
                                for (index, named_field) in fields.iter().enumerate() {
                                    if named_field.attr.skip {
                                        has_skipped = true;
                                    } else {
                                        let orig_name = &named_field.name;
                                        let bind = Ident::new(
                                            &format!("__field_{index}"),
                                            Span::call_site(),
                                        );
                                        field_pats.push(quote! { #orig_name: #bind });
                                        field_binds.push(bind);
                                    }
                                }
                                let rest = has_skipped.then(|| quote!(..));
                                arms.push(quote! {
                                    Self::#var_name { #( #field_pats, )* #rest } => {
                                        let writer = <u8 as #crate_name::StrictEncode>::strict_encode(&#tag, writer)?;
                                        #( let writer = #crate_name::StrictEncode::strict_encode(#field_binds, writer)?; )*
                                        ::core::result::Result::Ok(writer)
                                    }
                                });
                            }
                        }
                    }

                    quote! {
                        fn strict_encode<W: #crate_name::WriteRaw>(
                            &self,
                            writer: W,
                        ) -> ::core::result::Result<W, #crate_name::IoError> {
                            #const_check
                            match self {
                                #( #arms )*
                            }
                        }
                    }
                }
            },
            DataInner::Union | DataInner::Uninhabited => unreachable!(),
        };

        Ok(self.impl_trait(quote!(StrictEncode), body))
    }
}
