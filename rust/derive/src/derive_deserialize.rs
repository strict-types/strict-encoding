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

use proc_macro2::{Span, TokenStream as TokenStream2};
use syn::{Error, Result};

use crate::params::{BoundMode, DataInner, ParsedFields, StrictDerive};

impl StrictDerive {
    /// Generates the `StrictDeserialize` trait implementation and a compile-time assertion that
    /// `<Self as StrictSerialize>::MaxLen` matches the container `max_len` parameter.
    pub fn derive_deserialize(&self) -> Result<TokenStream2> {
        self.reject_unsupported("StrictDeserialize")?;

        match &self.inner {
            DataInner::Struct(ParsedFields::Unit) => {
                return Err(Error::new(
                    Span::call_site(),
                    "StrictDeserialize must not be derived on unit types. Use just a unit type \
                     instead when encoding parent structure.",
                ));
            }
            DataInner::Struct(parsed @ ParsedFields::Named(_)) => {
                parsed.validate_field_count(self.conf.span, "struct")?;
            }
            DataInner::Struct(parsed @ ParsedFields::Unnamed(_)) => {
                parsed.validate_field_count(self.conf.span, "tuple struct")?;
            }
            _ => {}
        }

        let Some(ref max_len) = self.conf.max_len else {
            return Err(Error::new(
                self.conf.span,
                "deriving `StrictDeserialize` requires the `max_len` argument in \
                 `#[strict_type(max_len = ...)]` or `#[strict_encoding(max_len = ...)]`",
            ));
        };

        let crate_name = &self.conf.strict_crate;
        let ident_name = &self.name;
        let generics = self.prepare_generics(BoundMode::Deserialize);
        let (impl_generics, ty_generics, where_clause) = generics.split_for_impl();

        Ok(quote! {
            #[automatically_derived]
            impl #impl_generics #crate_name::StrictDeserialize for #ident_name #ty_generics #where_clause {}

            const _: () = {
                trait __AssertMaxLen<__M>: #crate_name::StrictSerialize<MaxLen = __M> {}
                #[automatically_derived]
                impl #impl_generics __AssertMaxLen<#crate_name::MaxLen<#max_len>>
                    for #ident_name #ty_generics #where_clause
                {
                }
            };
        })
    }
}
