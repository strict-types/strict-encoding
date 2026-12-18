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
use syn::{Error, Path, Result};

use crate::params::{
    DataInner, NamedFieldInfo, ParsedFields, ResolvedEnum, StrictDerive, UnnamedFieldInfo,
};

fn derive_struct_fields(
    fields: &[NamedFieldInfo],
    self_name: TokenStream2,
    crate_name: &Path,
) -> TokenStream2 {
    let mut decoded = Vec::with_capacity(fields.len());
    let mut skipped = Vec::new();
    for named_field in fields {
        if named_field.attr.skip {
            skipped.push(&named_field.name);
        } else {
            decoded.push(&named_field.name);
        }
    }
    quote! {
        ::core::result::Result::Ok(#self_name {
            #( #decoded: #crate_name::StrictDecode::strict_decode(reader)?, )*
            #( #skipped: ::core::default::Default::default(), )*
        })
    }
}

fn derive_tuple_fields(
    fields: &[UnnamedFieldInfo],
    self_name: TokenStream2,
    crate_name: &Path,
) -> TokenStream2 {
    let mut field_idx = Vec::with_capacity(fields.len());
    let mut field_vars = Vec::with_capacity(fields.len());
    for (index, field) in fields.iter().enumerate() {
        if field.attr.skip {
            field_vars.push(quote! { ::core::default::Default::default() });
        } else {
            let bind = Ident::new(&format!("__field_{index}"), Span::call_site());
            field_vars.push(quote! { #bind });
            field_idx.push(bind);
        }
    }
    quote! {
        #( let #field_idx = #crate_name::StrictDecode::strict_decode(reader)?; )*
        ::core::result::Result::Ok(#self_name( #( #field_vars ),* ))
    }
}

impl StrictDerive {
    pub fn derive_decode(&self) -> Result<TokenStream2> {
        self.reject_unsupported("StrictDecode")?;

        let crate_name = &self.conf.strict_crate;

        let body = match &self.inner {
            DataInner::Struct(ParsedFields::Unit) => {
                return Err(Error::new(
                    Span::call_site(),
                    "StrictDecode must not be derived on a unit types. Use just a unit type \
                     instead when encoding parent structure.",
                ));
            }
            DataInner::Struct(ref parsed @ ParsedFields::Named(ref fields)) => {
                parsed.validate_field_count(self.conf.span, "struct")?;
                let inner = derive_struct_fields(fields, quote! { Self }, crate_name);
                quote! {
                    fn strict_decode(
                        reader: &mut impl #crate_name::ReadRaw,
                    ) -> ::core::result::Result<Self, #crate_name::DecodeError> {
                        #inner
                    }
                }
            }
            DataInner::Struct(ref parsed @ ParsedFields::Unnamed(ref fields)) => {
                parsed.validate_field_count(self.conf.span, "tuple struct")?;
                let inner = derive_tuple_fields(fields, quote! { Self }, crate_name);
                quote! {
                    fn strict_decode(
                        reader: &mut impl #crate_name::ReadRaw,
                    ) -> ::core::result::Result<Self, #crate_name::DecodeError> {
                        #inner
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
                        fn strict_decode(
                            reader: &mut impl #crate_name::ReadRaw,
                        ) -> ::core::result::Result<Self, #crate_name::DecodeError> {
                            #const_check
                            let tag = <u8 as #crate_name::StrictDecode>::strict_decode(reader)?;
                            match tag {
                                #( x if x == (Self::#var_name as u8) => ::core::result::Result::Ok(Self::#var_name), )*
                                wrong => ::core::result::Result::Err(#crate_name::DecodeError::EnumTagNotKnown(
                                    ::core::convert::From::from(::core::any::type_name::<Self>()),
                                    wrong,
                                )),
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
                        let empty_ctor = match &var.fields {
                            ParsedFields::Unit => Some(quote! { Self::#var_name }),
                            ParsedFields::Unnamed(fields) if fields.is_empty() => {
                                Some(quote! { Self::#var_name() })
                            }
                            ParsedFields::Named(fields) if fields.is_empty() => {
                                Some(quote! { Self::#var_name {} })
                            }
                            _ => None,
                        };
                        if let Some(ctor) = empty_ctor {
                            arms.push(quote! {
                                #tag => ::core::result::Result::Ok(#ctor),
                            });
                            continue;
                        }
                        let arm = match &var.fields {
                            ParsedFields::Unit => unreachable!(),
                            ParsedFields::Unnamed(fields) => {
                                let inner = derive_tuple_fields(
                                    fields,
                                    quote! { Self::#var_name },
                                    crate_name,
                                );
                                quote! {
                                    #tag => {
                                        #inner
                                    }
                                }
                            }
                            ParsedFields::Named(fields) => {
                                let inner = derive_struct_fields(
                                    fields,
                                    quote! { Self::#var_name },
                                    crate_name,
                                );
                                quote! {
                                    #tag => #inner,
                                }
                            }
                        };
                        arms.push(arm);
                    }

                    quote! {
                        fn strict_decode(
                            reader: &mut impl #crate_name::ReadRaw,
                        ) -> ::core::result::Result<Self, #crate_name::DecodeError> {
                            #const_check
                            let tag = <u8 as #crate_name::StrictDecode>::strict_decode(reader)?;
                            match tag {
                                #( #arms )*
                                #[allow(unreachable_patterns)]
                                wrong => ::core::result::Result::Err(#crate_name::DecodeError::UnionTagNotKnown(
                                    ::core::convert::From::from(::core::any::type_name::<Self>()),
                                    wrong,
                                )),
                            }
                        }
                    }
                }
            },
            DataInner::Union | DataInner::Uninhabited => unreachable!(),
        };

        Ok(self.impl_trait(quote!(StrictDecode), body))
    }
}
