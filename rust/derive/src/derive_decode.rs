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
use syn::{Error, Result};

use crate::params::{
    DataInner, EnumKind, NamedFieldInfo, ParsedFields, StrictDerive, UnnamedFieldInfo,
};

fn derive_struct_fields(fields: &[NamedFieldInfo], self_name: TokenStream2) -> TokenStream2 {
    let mut skipped = Vec::new();
    let mut field_name = Vec::with_capacity(fields.len());
    let mut field_rename = Vec::with_capacity(fields.len());
    for named_field in fields {
        let name = &named_field.name;
        if named_field.attr.skip {
            skipped.push(name);
        } else {
            field_name.push(name);
            field_rename.push(named_field.attr.field_name(name));
        }
    }
    quote! {
        #( let #field_name = r.read_field(fname!(#field_rename))?; )*
        ::core::result::Result::Ok(#self_name {
            #(#field_name,)*
            #(#skipped: ::core::default::Default::default()),*
        })
    }
}

fn derive_tuple_fields(fields: &[UnnamedFieldInfo], self_name: TokenStream2) -> TokenStream2 {
    let mut field_idx = Vec::with_capacity(fields.len());
    let mut field_vars = Vec::with_capacity(fields.len());
    for (index, field) in fields.iter().enumerate() {
        if field.attr.skip {
            field_vars.push(quote! { ::core::default::Default::default() });
        } else {
            let index = Ident::new(&format!("_{index}"), Span::call_site());
            field_vars.push(quote! { #index });
            field_idx.push(index);
        }
    }
    quote! {
        #( let #field_idx = r.read_field()?; )*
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
                let inner = derive_struct_fields(fields, quote! { Self });
                quote! {
                    fn strict_decode(
                        reader: &mut impl #crate_name::TypedRead,
                    ) -> ::core::result::Result<Self, #crate_name::DecodeError> {
                        use #crate_name::{TypedRead, ReadStruct, fname};
                        reader.read_struct(|r| {
                            #inner
                        })
                    }
                }
            }
            DataInner::Struct(ref parsed @ ParsedFields::Unnamed(ref fields)) => {
                parsed.validate_field_count(self.conf.span, "tuple struct")?;
                let inner = derive_tuple_fields(fields, quote! { Self });
                quote! {
                    fn strict_decode(
                        reader: &mut impl #crate_name::TypedRead,
                    ) -> ::core::result::Result<Self, #crate_name::DecodeError> {
                        use #crate_name::{TypedRead, ReadTuple};
                        reader.read_tuple(|r| {
                            #inner
                        })
                    }
                }
            }
            DataInner::Enum {
                kind: EnumKind::Primitive,
                ..
            } => quote! {
                fn strict_decode(
                    reader: &mut impl #crate_name::TypedRead,
                ) -> ::core::result::Result<Self, #crate_name::DecodeError> {
                    use #crate_name::TypedRead;
                    reader.read_enum()
                }
            },
            DataInner::Enum {
                kind: EnumKind::Associated,
                variants,
                ..
            } => {
                let mut read_variants = Vec::with_capacity(variants.len());
                for var in variants {
                    let var_name = &var.name;
                    let name = var.attr.variant_name(var_name);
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
                        read_variants.push(quote! {
                            #name => ::core::result::Result::Ok(#ctor),
                        });
                        continue;
                    }
                    var.fields.validate_field_count(var_name.span(), "enum variant")?;
                    let arm = match &var.fields {
                        ParsedFields::Unit => unreachable!(),
                        ParsedFields::Unnamed(fields) => {
                            let inner = derive_tuple_fields(fields, quote! { Self::#var_name });
                            quote! {
                                #name => r.read_tuple(|r| {
                                    #inner
                                }),
                            }
                        }
                        ParsedFields::Named(fields) => {
                            let inner = derive_struct_fields(fields, quote! { Self::#var_name });
                            quote! {
                                #name => r.read_struct(|r| {
                                    #inner
                                }),
                            }
                        }
                    };
                    read_variants.push(arm);
                }

                quote! {
                    fn strict_decode(
                        reader: &mut impl #crate_name::TypedRead,
                    ) -> ::core::result::Result<Self, #crate_name::DecodeError> {
                        #[allow(unused_imports)]
                        use #crate_name::{TypedRead, ReadUnion, ReadTuple, ReadStruct, fname};
                        reader.read_union(|field_name, r| {
                            match field_name.as_str() {
                                #( #read_variants )*
                                _ => unreachable!(),
                            }
                        })
                    }
                }
            }
            DataInner::Union | DataInner::Uninhabited => unreachable!(),
        };

        Ok(self.impl_trait(quote!(StrictDecode), body))
    }
}
