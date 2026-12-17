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

// Coding conventions
#![recursion_limit = "256"]
#![forbid(unsafe_code)]

//! Derivation macros for strict encoding. To learn more about strict encoding
//! please check the `strict_encoding` crate.
//!
//! # Derivation macros
//!
//! This library exports the following derivation macros:
//! - `#[derive(`[`StrictDumb`]`)]`
//! - `#[derive(`[`StrictType`]`)]`
//! - `#[derive(`[`StrictEncode`]`)]`
//! - `#[derive(`[`StrictDecode`]`)]`
//!
//! # Attributes
//!
//! Behavior of the derivation macros can be customized with the `#[strict_type(...)]`
//! attribute at container, variant, and field levels:
//! - **Container level**: `lib = ...` (required), `crate = ...`, `rename = "..."`, `dumb = ...`,
//!   `tags = repr | order | custom`, `into_u8`, `try_from_u8`.
//! - **Variant level**: `tag = ...`, `rename = "..."`, `dumb`.
//! - **Field level**: `rename = "..."`, `dumb = ...`, `skip`.

#[macro_use]
extern crate quote;
extern crate proc_macro;
#[macro_use]
extern crate syn;

pub(crate) mod params;
mod derive_dumb;
mod derive_type;
mod derive_encode;
mod derive_decode;

use proc_macro::TokenStream;
use syn::DeriveInput;

use crate::params::StrictDerive;

/// Derives [`StrictDumb`] implementation for the type.
#[proc_macro_derive(StrictDumb, attributes(strict_type))]
pub fn derive_strict_dumb(input: TokenStream) -> TokenStream {
    let derive_input = parse_macro_input!(input as DeriveInput);
    StrictDerive::try_from(derive_input)
        .and_then(|engine| engine.derive_dumb())
        .unwrap_or_else(|e| e.to_compile_error())
        .into()
}

/// Derives [`StrictType`] implementation for the type.
#[proc_macro_derive(StrictType, attributes(strict_type))]
pub fn derive_strict_type(input: TokenStream) -> TokenStream {
    let derive_input = parse_macro_input!(input as DeriveInput);
    StrictDerive::try_from(derive_input)
        .and_then(|engine| engine.derive_type())
        .unwrap_or_else(|e| e.to_compile_error())
        .into()
}

/// Derives [`StrictEncode`] implementation for the type.
#[proc_macro_derive(StrictEncode, attributes(strict_type))]
pub fn derive_strict_encode(input: TokenStream) -> TokenStream {
    let derive_input = parse_macro_input!(input as DeriveInput);
    StrictDerive::try_from(derive_input)
        .and_then(|engine| engine.derive_encode())
        .unwrap_or_else(|e| e.to_compile_error())
        .into()
}

/// Derives [`StrictDecode`] implementation for the type.
#[proc_macro_derive(StrictDecode, attributes(strict_type))]
pub fn derive_strict_decode(input: TokenStream) -> TokenStream {
    let derive_input = parse_macro_input!(input as DeriveInput);
    StrictDerive::try_from(derive_input)
        .and_then(|engine| engine.derive_decode())
        .unwrap_or_else(|e| e.to_compile_error())
        .into()
}

#[cfg(test)]
mod tests {
    use syn::DeriveInput;

    use crate::params::StrictDerive;

    #[test]
    fn reject_all_skipped_struct_and_tuple() {
        let input: DeriveInput = parse_quote! {
            #[strict_type(lib = "TestLib")]
            struct AllSkippedNamed {
                #[strict_type(skip)]
                a: u8,
            }
        };
        let engine = StrictDerive::try_from(input).unwrap();
        assert!(engine.derive_type().unwrap_err().to_string().contains("non-skipped field"));
        assert!(engine.derive_encode().unwrap_err().to_string().contains("non-skipped field"));
        assert!(engine.derive_decode().unwrap_err().to_string().contains("non-skipped field"));

        let input: DeriveInput = parse_quote! {
            #[strict_type(lib = "TestLib")]
            struct AllSkippedTuple(#[strict_type(skip)] u8, #[strict_type(skip)] u16);
        };
        let engine = StrictDerive::try_from(input).unwrap();
        assert!(engine.derive_type().unwrap_err().to_string().contains("non-skipped field"));
    }

    #[test]
    fn reject_all_skipped_enum_variant() {
        let input: DeriveInput = parse_quote! {
            #[strict_type(lib = "TestLib", tags = order)]
            enum BadEnum {
                Ok(u8),
                Bad(#[strict_type(skip)] u16),
            }
        };
        let engine = StrictDerive::try_from(input).unwrap();
        assert!(engine.derive_type().unwrap_err().to_string().contains("non-skipped field"));
        assert!(engine.derive_encode().unwrap_err().to_string().contains("non-skipped field"));
        assert!(engine.derive_decode().unwrap_err().to_string().contains("non-skipped field"));
    }

    #[test]
    fn reject_duplicate_dumb_variants() {
        let input: DeriveInput = parse_quote! {
            #[strict_type(lib = "TestLib", tags = repr)]
            #[repr(u8)]
            enum TwoDumbs {
                #[strict_type(dumb)]
                A = 0,
                #[strict_type(dumb)]
                B = 1,
            }
        };
        let engine = StrictDerive::try_from(input).unwrap();
        assert!(engine.derive_dumb().unwrap_err().to_string().contains("only a single"));
    }

    #[test]
    fn reject_removed_with_attribute() {
        let input: DeriveInput = parse_quote! {
            #[strict_type(lib = "TestLib", with = custom_mod)]
            struct Unsupported(u8);
        };
        assert!(StrictDerive::try_from(input).is_err());
    }
}
