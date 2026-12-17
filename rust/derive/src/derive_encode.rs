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

use crate::params::{DataInner, EnumKind, ParsedFields, StrictDerive};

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
            DataInner::Struct(ParsedFields::Named(fields)) => {
                let mut orig_name = Vec::with_capacity(fields.len());
                let mut field_name = Vec::with_capacity(fields.len());
                for named_field in fields {
                    if !named_field.attr.skip {
                        orig_name.push(&named_field.name);
                        field_name.push(named_field.attr.field_name(&named_field.name));
                    }
                }
                quote! {
                    fn strict_encode<W: #crate_name::TypedWrite>(
                        &self,
                        writer: W,
                    ) -> ::core::result::Result<W, #crate_name::WriteError> {
                        use #crate_name::{TypedWrite, WriteStruct, fname};
                        writer.write_struct::<Self>(|w| {
                            ::core::result::Result::Ok(w
                                #( .write_field(fname!(#field_name), &self.#orig_name)? )*
                                .complete())
                        })
                    }
                }
            }
            DataInner::Struct(ParsedFields::Unnamed(fields)) => {
                let no = fields
                    .iter()
                    .enumerate()
                    .filter(|(_, field)| !field.attr.skip)
                    .map(|(index, _)| Index::from(index));
                quote! {
                    fn strict_encode<W: #crate_name::TypedWrite>(
                        &self,
                        writer: W,
                    ) -> ::core::result::Result<W, #crate_name::WriteError> {
                        use #crate_name::{TypedWrite, WriteTuple};
                        writer.write_tuple::<Self>(|w| {
                            ::core::result::Result::Ok(w
                                #( .write_field(&self.#no)? )*
                                .complete())
                        })
                    }
                }
            }
            DataInner::Enum {
                kind: EnumKind::Primitive,
                ..
            } => quote! {
                fn strict_encode<W: #crate_name::TypedWrite>(
                    &self,
                    writer: W,
                ) -> ::core::result::Result<W, #crate_name::WriteError> {
                    use #crate_name::TypedWrite;
                    writer.write_enum(*self)
                }
            },
            DataInner::Enum {
                kind: EnumKind::Associated,
                variants,
                ..
            } => {
                let mut define_variants = Vec::with_capacity(variants.len());
                let mut write_variants = Vec::with_capacity(variants.len());
                for var in variants {
                    let var_name = &var.name;
                    let name = var.attr.variant_name(var_name);
                    match &var.fields {
                        ParsedFields::Unit => {
                            define_variants.push(quote! {
                                .define_unit(vname!(#name))
                            });
                            write_variants.push(quote! {
                                Self::#var_name => writer.write_unit(vname!(#name))?,
                            });
                        }
                        ParsedFields::Unnamed(fields) if fields.is_empty() => {
                            define_variants.push(quote! {
                                .define_unit(vname!(#name))
                            });
                            write_variants.push(quote! {
                                Self::#var_name() => writer.write_unit(vname!(#name))?,
                            });
                        }
                        ParsedFields::Named(fields) if fields.is_empty() => {
                            define_variants.push(quote! {
                                .define_unit(vname!(#name))
                            });
                            write_variants.push(quote! {
                                Self::#var_name {} => writer.write_unit(vname!(#name))?,
                            });
                        }
                        ParsedFields::Unnamed(fields) => {
                            let mut field_ty = Vec::with_capacity(fields.len());
                            let mut field_pat = Vec::with_capacity(fields.len());
                            let mut field_idx = Vec::with_capacity(fields.len());
                            for (index, field) in fields.iter().enumerate() {
                                if field.attr.skip {
                                    field_pat.push(quote! { _ });
                                } else {
                                    let ty = &field.ty;
                                    let index = Ident::new(&format!("_{index}"), Span::call_site());
                                    field_ty.push(ty);
                                    field_pat.push(quote! { #index });
                                    field_idx.push(index);
                                }
                            }
                            define_variants.push(quote! {
                                .define_tuple(vname!(#name), |d| {
                                    d #( .define_field::<#field_ty>() )* .complete()
                                })
                            });
                            write_variants.push(quote! {
                                Self::#var_name( #( #field_pat ),* ) => writer.write_tuple(vname!(#name), |w| {
                                    ::core::result::Result::Ok(w #( .write_field(#field_idx)? )* .complete())
                                })?,
                            });
                        }
                        ParsedFields::Named(fields) => {
                            let mut field_ty = Vec::with_capacity(fields.len());
                            let mut field_name = Vec::with_capacity(fields.len());
                            let mut field_rename = Vec::with_capacity(fields.len());
                            let mut has_skipped = false;
                            for named_field in fields {
                                if named_field.attr.skip {
                                    has_skipped = true;
                                } else {
                                    let name = &named_field.name;
                                    let rename = named_field.attr.field_name(name);
                                    field_ty.push(&named_field.ty);
                                    field_name.push(name);
                                    field_rename.push(quote! { fname!(#rename) });
                                }
                            }
                            let rest = has_skipped.then(|| quote!(..));

                            define_variants.push(quote! {
                                .define_struct(vname!(#name), |d| {
                                    d #( .define_field::<#field_ty>(#field_rename) )* .complete()
                                })
                            });
                            write_variants.push(quote! {
                                Self::#var_name { #( #field_name, )* #rest } => writer.write_struct(vname!(#name), |w| {
                                    ::core::result::Result::Ok(w #( .write_field(#field_rename, #field_name)? )* .complete())
                                })?,
                            });
                        }
                    }
                }

                quote! {
                    fn strict_encode<W: #crate_name::TypedWrite>(
                        &self,
                        writer: W,
                    ) -> ::core::result::Result<W, #crate_name::WriteError> {
                        #[allow(unused_imports)]
                        use #crate_name::{TypedWrite, DefineUnion, WriteUnion, DefineTuple, DefineStruct, WriteTuple, WriteStruct, fname, vname};
                        writer.write_union::<Self>(|definer| {
                            let writer = definer
                                #( #define_variants )*
                                .complete();

                            ::core::result::Result::Ok(match self {
                                #( #write_variants )*
                            }.complete())
                        })
                    }
                }
            }
            DataInner::Union | DataInner::Uninhabited => unreachable!(),
        };

        Ok(self.impl_trait(quote!(StrictEncode), body))
    }
}
