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
#![deny(
    non_upper_case_globals,
    non_camel_case_types,
    non_snake_case,
    unused_mut,
    unused_imports,
    dead_code,
    missing_docs
)]

//! Derivation macros for strict binary encoding. To learn more about strict encoding
//! please check the `strict_encoding` crate.
//!
//! # Derivation macros
//!
//! This library exports the following derivation macros:
//! - `#[derive(`[`StrictEncode`]`)]`
//! - `#[derive(`[`StrictDecode`]`)]`
//! - `#[derive(`[`StrictSerialize`]`)]`
//! - `#[derive(`[`StrictDeserialize`]`)]`
//!
//! # Attributes
//!
//! Behavior of the derivation macros can be customized with `#[strict_type(...)]` (shared with
//! `strict_types` derive macros so a single attribute works across all traits) or
//! `#[strict_encoding(...)]`:
//! - **Container level**:
//!   - `crate` / `crate = ...`: specifies the path to the `strict_encoding` crate.
//!     `#[strict_encoding(crate = ...)]` takes precedence over `#[strict_type(crate = ...)]`
//!     (falling back to `strict_encoding` when omitted). When co-deriving `StrictType`/`StrictDumb`
//!     with a custom `#[strict_type(crate = my_strict_types)]` that does not re-export
//!     `strict_encoding` root traits, add `#[strict_encoding(crate = strict_encoding)]`.
//!   - `max_len = ...`: required when deriving [`StrictSerialize`] or [`StrictDeserialize`]; sets
//!     `type MaxLen = MaxLen<...>` (accepts a `usize` integer literal, constant path, or `const`
//!     expression) and verifies serialization/deserialization bound agreement at compile time.
//!   - `tags = repr | order | custom`: required on enums when deriving [`StrictEncode`] or
//!     [`StrictDecode`] (rejected on structs).
//!   - `rename = "..."`: overrides the deterministic type name reported in
//!     `DecodeError::EnumTagNotKnown` and `DecodeError::UnionTagNotKnown`
//!     (`#[strict_encoding(rename = "...")]` takes precedence over `#[strict_type(rename =
//!     "...")]`, defaulting to the bare Rust identifier).
//!   - `lib = ...`, `dumb = ...`, `into_u8`, and `try_from_u8`: accepted as optional ignored
//!     parameters for seamless coexistence with `#[derive(StrictDumb, StrictType)]`.
//! - **Variant level**: `tag = ...` (`u8` integer literal). `rename = "..."` and `dumb` are
//!   accepted and ignored. Tuple and struct enum variants must contain `1..=255` non-skipped
//!   fields; use unit variants (`Variant`) for payload-less tags.
//! - **Field level**: `skip` (omits field during encoding and initializes with `Default::default()`
//!   during decoding). `rename = "..."` (named fields) and `dumb = ...` are accepted and ignored.
//!   **Important:** `Ord` and `Eq` implementations on `BTreeSet` elements and `BTreeMap` keys must
//!   not depend on `skip` fields, since skipped fields reset to `Default::default()` upon decoding.

#[macro_use]
extern crate quote;
extern crate proc_macro;
#[macro_use]
extern crate syn;

pub(crate) mod params;
mod derive_encode;
mod derive_decode;
mod derive_serialize;
mod derive_deserialize;

use proc_macro::TokenStream;
use syn::DeriveInput;

use crate::params::StrictDerive;

/// Derives `StrictEncode` implementation for the type.
///
/// ```
/// use strict_encoding::{StrictDecode, StrictEncode};
///
/// #[derive(Copy, Clone, PartialEq, Eq, Debug, StrictEncode, StrictDecode)]
/// #[strict_type(tags = repr)]
/// #[repr(u16)]
/// enum ValidRepr {
///     Zero = 0,
///     Max = 255,
/// }
/// ```
///
/// Out-of-range (`> 255` or negative) enum discriminants on `tags = repr` enums are rejected at
/// compile time via `const` evaluation:
///
/// ```compile_fail
/// use strict_encoding::StrictEncode;
///
/// #[derive(StrictEncode)]
/// #[strict_type(tags = repr)]
/// #[repr(u16)]
/// enum OverflowRepr {
///     Small = 1,
///     TooLarge = 256,
/// }
/// ```
///
/// ```compile_fail
/// use strict_encoding::StrictEncode;
///
/// #[derive(StrictEncode)]
/// #[strict_type(tags = repr)]
/// #[repr(i8)]
/// enum NegativeRepr {
///     Neg = -1,
///     Zero = 0,
/// }
/// ```
///
/// ```compile_fail
/// use strict_encoding::StrictEncode;
///
/// #[derive(StrictEncode)]
/// #[strict_type(tags = custom)]
/// enum DuplicateCustomTags {
///     #[strict_type(tag = 0x10)]
///     First(u8),
///     #[strict_type(tag = 16)]
///     Second(u16),
/// }
/// ```
#[proc_macro_derive(StrictEncode, attributes(strict_type, strict_encoding))]
pub fn derive_strict_encode(input: TokenStream) -> TokenStream {
    let derive_input = parse_macro_input!(input as DeriveInput);
    StrictDerive::try_from(derive_input)
        .and_then(|engine| engine.derive_encode())
        .unwrap_or_else(|e| e.to_compile_error())
        .into()
}

/// Derives `StrictDecode` implementation for the type.
///
/// Discriminants exceeding `u8` (including `257` which would otherwise truncate to `1`) are
/// rejected at compile time even when deriving only `StrictDecode`:
///
/// ```compile_fail
/// use strict_encoding::StrictDecode;
///
/// #[derive(StrictDecode)]
/// #[strict_type(tags = repr)]
/// #[repr(u16)]
/// enum TruncatedCollision {
///     One = 1,
///     TwoFiftySeven = 257,
/// }
/// ```
#[proc_macro_derive(StrictDecode, attributes(strict_type, strict_encoding))]
pub fn derive_strict_decode(input: TokenStream) -> TokenStream {
    let derive_input = parse_macro_input!(input as DeriveInput);
    StrictDerive::try_from(derive_input)
        .and_then(|engine| engine.derive_decode())
        .unwrap_or_else(|e| e.to_compile_error())
        .into()
}

/// Derives `StrictSerialize` implementation for the type using the container `max_len` parameter.
///
/// ```
/// use strict_encoding::{StrictDecode, StrictDeserialize, StrictEncode, StrictSerialize};
///
/// #[derive(
///     Clone,
///     PartialEq,
///     Eq,
///     Debug,
///     StrictEncode,
///     StrictDecode,
///     StrictSerialize,
///     StrictDeserialize
/// )]
/// #[strict_type(max_len = 64)]
/// struct Frame(u16, [u8; 4]);
///
/// let frame = Frame(0x0102, [1, 2, 3, 4]);
/// let bytes = frame.to_strict_serialized().unwrap();
/// assert_eq!(Frame::from_strict_serialized(bytes).unwrap(), frame);
/// ```
///
/// Omitting `max_len` is rejected at compile time:
///
/// ```compile_fail
/// use strict_encoding::{StrictEncode, StrictSerialize};
///
/// #[derive(StrictEncode, StrictSerialize)]
/// struct MissingMaxLen(u8);
/// ```
#[proc_macro_derive(StrictSerialize, attributes(strict_type, strict_encoding))]
pub fn derive_strict_serialize(input: TokenStream) -> TokenStream {
    let derive_input = parse_macro_input!(input as DeriveInput);
    StrictDerive::try_from(derive_input)
        .and_then(|engine| engine.derive_serialize())
        .unwrap_or_else(|e| e.to_compile_error())
        .into()
}

/// Derives `StrictDeserialize` implementation for the type, enforcing that `max_len` matches
/// `<Self as StrictSerialize>::MaxLen` at compile time.
///
/// Omitting `max_len` or mismatching a manual `StrictSerialize` implementation is rejected at
/// compile time:
///
/// ```compile_fail
/// use strict_encoding::{StrictDecode, StrictDeserialize, StrictEncode, StrictSerialize};
///
/// #[derive(StrictEncode, StrictDecode, StrictDeserialize)]
/// struct MissingMaxLen(u8);
/// ```
///
/// ```compile_fail
/// use strict_encoding::{MaxLen, StrictDecode, StrictDeserialize, StrictEncode, StrictSerialize};
///
/// #[derive(StrictEncode, StrictDecode, StrictDeserialize)]
/// #[strict_type(max_len = 32)]
/// struct MismatchedMaxLen(u8);
///
/// impl StrictSerialize for MismatchedMaxLen {
///     type MaxLen = MaxLen<16>;
/// }
/// ```
#[proc_macro_derive(StrictDeserialize, attributes(strict_type, strict_encoding))]
pub fn derive_strict_deserialize(input: TokenStream) -> TokenStream {
    let derive_input = parse_macro_input!(input as DeriveInput);
    StrictDerive::try_from(derive_input)
        .and_then(|engine| engine.derive_deserialize())
        .unwrap_or_else(|e| e.to_compile_error())
        .into()
}

#[cfg(test)]
mod tests {
    use proc_macro2::Span;
    use syn::{DeriveInput, Ident};

    use crate::params::StrictDerive;

    #[test]
    fn reject_unit_struct_union_and_uninhabited_enum() {
        let unit_struct: DeriveInput = parse_quote! {
            struct UnitStruct;
        };
        let engine = StrictDerive::try_from(unit_struct).unwrap();
        assert!(engine.derive_encode().unwrap_err().to_string().contains("unit types"));
        assert!(engine.derive_decode().unwrap_err().to_string().contains("unit types"));

        let c_union: DeriveInput = parse_quote! {
            union RawUnion {
                a: u8,
                b: u16,
            }
        };
        let engine = StrictDerive::try_from(c_union).unwrap();
        assert!(engine.derive_encode().unwrap_err().to_string().contains("unions"));
        assert!(engine.derive_decode().unwrap_err().to_string().contains("unions"));

        let empty_enum: DeriveInput = parse_quote! {
            #[strict_type(tags = repr)]
            enum Never {}
        };
        let engine = StrictDerive::try_from(empty_enum).unwrap();
        assert!(engine.derive_encode().unwrap_err().to_string().contains("uninhabited enums"));
        assert!(engine.derive_decode().unwrap_err().to_string().contains("uninhabited enums"));
    }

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
        assert!(engine.derive_encode().unwrap_err().to_string().contains("non-skipped field"));
        assert!(engine.derive_decode().unwrap_err().to_string().contains("non-skipped field"));

        let input: DeriveInput = parse_quote! {
            struct AllSkippedTuple(#[strict_type(skip)] u8, #[strict_encoding(skip)] u16);
        };
        let engine = StrictDerive::try_from(input).unwrap();
        assert!(engine.derive_encode().unwrap_err().to_string().contains("non-skipped field"));
        assert!(engine.derive_decode().unwrap_err().to_string().contains("non-skipped field"));

        let empty_braced: DeriveInput = parse_quote! {
            struct EmptyBraced {}
        };
        let engine = StrictDerive::try_from(empty_braced).unwrap();
        assert!(engine.derive_encode().unwrap_err().to_string().contains("non-skipped field"));
        assert!(engine.derive_decode().unwrap_err().to_string().contains("non-skipped field"));
    }

    #[test]
    fn enforce_255_non_skipped_field_limit() {
        let fields_256 = (0..256).map(|i| {
            let id = Ident::new(&format!("f_{i}"), Span::call_site());
            quote! { #id: u8 }
        });
        let too_many: DeriveInput = parse_quote! {
            struct TooManyFields {
                #( #fields_256 ),*
            }
        };
        let engine = StrictDerive::try_from(too_many).unwrap();
        assert!(engine.derive_encode().unwrap_err().to_string().contains("more than 255"));
        assert!(engine.derive_decode().unwrap_err().to_string().contains("more than 255"));

        // 255 non-skipped + 3 skipped fields is valid
        let fields_255 = (0..255).map(|i| {
            let id = Ident::new(&format!("f_{i}"), Span::call_site());
            quote! { #id: u8 }
        });
        let ok_with_skips: DeriveInput = parse_quote! {
            struct MaxFieldsWithSkips {
                #( #fields_255, )*
                #[strict_type(skip)]
                s0: u8,
                #[strict_type(skip)]
                s1: u8,
                #[strict_type(skip)]
                s2: u8,
            }
        };
        let engine = StrictDerive::try_from(ok_with_skips).unwrap();
        assert!(engine.derive_encode().is_ok());
        assert!(engine.derive_decode().is_ok());
    }

    #[test]
    fn reject_all_skipped_and_empty_enum_variants() {
        let input: DeriveInput = parse_quote! {
            #[strict_type(lib = "TestLib", tags = order)]
            enum BadTupleVariant {
                Ok(u8),
                Bad(#[strict_type(skip)] u16),
            }
        };
        let engine = StrictDerive::try_from(input).unwrap();
        assert!(engine.derive_encode().unwrap_err().to_string().contains("non-skipped field"));
        assert!(engine.derive_decode().unwrap_err().to_string().contains("non-skipped field"));

        let input: DeriveInput = parse_quote! {
            #[strict_type(tags = order)]
            enum BadNamedVariant {
                Ok { a: u8 },
                Bad { #[strict_type(skip)] a: u16 },
            }
        };
        let engine = StrictDerive::try_from(input).unwrap();
        assert!(engine.derive_encode().unwrap_err().to_string().contains("non-skipped field"));
        assert!(engine.derive_decode().unwrap_err().to_string().contains("non-skipped field"));

        let empty_tuple_var: DeriveInput = parse_quote! {
            #[strict_type(tags = order)]
            enum BadEmptyTuple {
                Empty(),
            }
        };
        let engine = StrictDerive::try_from(empty_tuple_var).unwrap();
        assert!(engine.derive_encode().unwrap_err().to_string().contains("non-skipped field"));
        assert!(engine.derive_decode().unwrap_err().to_string().contains("non-skipped field"));

        let empty_named_var: DeriveInput = parse_quote! {
            #[strict_type(tags = order)]
            enum BadEmptyNamed {
                Empty {},
            }
        };
        let engine = StrictDerive::try_from(empty_named_var).unwrap();
        assert!(engine.derive_encode().unwrap_err().to_string().contains("non-skipped field"));
        assert!(engine.derive_decode().unwrap_err().to_string().contains("non-skipped field"));
    }

    #[test]
    fn reject_invalid_enum_tag_modes_and_missing_custom_tags() {
        let missing_tags: DeriveInput = parse_quote! {
            enum NoTags {
                A,
                B,
            }
        };
        let engine = StrictDerive::try_from(missing_tags).unwrap();
        assert!(engine.derive_encode().unwrap_err().to_string().contains("`tags` argument"));
        assert!(engine.derive_decode().unwrap_err().to_string().contains("`tags` argument"));

        let bad_tags_mode: DeriveInput = parse_quote! {
            #[strict_type(tags = alphabetical)]
            enum BadTagsMode {
                A,
                B,
            }
        };
        assert!(StrictDerive::try_from(bad_tags_mode).is_err());

        let prim_non_repr: DeriveInput = parse_quote! {
            #[strict_type(tags = order)]
            enum PrimOrder {
                A,
                B,
            }
        };
        let engine = StrictDerive::try_from(prim_non_repr).unwrap();
        assert!(engine.derive_encode().unwrap_err().to_string().contains("tags = repr"));
        assert!(engine.derive_decode().unwrap_err().to_string().contains("tags = repr"));

        let prim_with_var_tag: DeriveInput = parse_quote! {
            #[strict_type(tags = repr)]
            #[repr(u8)]
            enum PrimWithVarTag {
                #[strict_type(tag = 9)]
                A = 1,
            }
        };
        let engine = StrictDerive::try_from(prim_with_var_tag).unwrap();
        assert!(engine.derive_encode().unwrap_err().to_string().contains("not allowed"));
        assert!(engine.derive_decode().unwrap_err().to_string().contains("not allowed"));

        let assoc_repr: DeriveInput = parse_quote! {
            #[strict_type(tags = repr)]
            #[repr(u8)]
            enum AssocRepr {
                A(u8) = 1,
            }
        };
        let engine = StrictDerive::try_from(assoc_repr).unwrap();
        assert!(engine
            .derive_encode()
            .unwrap_err()
            .to_string()
            .contains("cannot use `tags = repr`"));
        assert!(engine
            .derive_decode()
            .unwrap_err()
            .to_string()
            .contains("cannot use `tags = repr`"));

        let custom_missing_tag: DeriveInput = parse_quote! {
            #[strict_type(tags = custom)]
            enum MissingCustomTag {
                #[strict_type(tag = 0x10)]
                First(u8),
                Second(u16),
            }
        };
        let engine = StrictDerive::try_from(custom_missing_tag).unwrap();
        assert!(engine
            .derive_encode()
            .unwrap_err()
            .to_string()
            .contains("tag is required for variant `Second`"));
        assert!(engine
            .derive_decode()
            .unwrap_err()
            .to_string()
            .contains("tag is required for variant `Second`"));
    }

    #[test]
    fn reject_out_of_range_duplicate_tags_and_over_256_variants() {
        let tag_256: DeriveInput = parse_quote! {
            #[strict_type(tags = custom)]
            enum OverflowTag {
                #[strict_type(tag = 256)]
                A(u8),
            }
        };
        assert!(StrictDerive::try_from(tag_256)
            .err()
            .unwrap()
            .to_string()
            .contains("must fit in `u8`"));

        let tag_hex_overflow: DeriveInput = parse_quote! {
            #[strict_type(tags = custom)]
            enum HexOverflowTag {
                #[strict_type(tag = 0x100)]
                A(u8),
            }
        };
        assert!(StrictDerive::try_from(tag_hex_overflow)
            .err()
            .unwrap()
            .to_string()
            .contains("must fit in `u8`"));

        let tag_negative: DeriveInput = parse_quote! {
            #[strict_type(tags = custom)]
            enum NegativeTag {
                #[strict_type(tag = -1)]
                A(u8),
            }
        };
        assert!(StrictDerive::try_from(tag_negative).is_err());

        let tag_bad_suffix: DeriveInput = parse_quote! {
            #[strict_type(tags = custom)]
            enum BadSuffixTag {
                #[strict_type(tag = 1u16)]
                A(u8),
            }
        };
        assert!(StrictDerive::try_from(tag_bad_suffix)
            .err()
            .unwrap()
            .to_string()
            .contains("must have type `u8`"));

        let dup_custom: DeriveInput = parse_quote! {
            #[strict_type(tags = custom)]
            enum DupCustom {
                #[strict_type(tag = 0x10)]
                First(u8),
                #[strict_type(tag = 16)]
                Second(u16),
            }
        };
        let engine = StrictDerive::try_from(dup_custom).unwrap();
        assert!(engine.derive_encode().unwrap_err().to_string().contains("duplicate variant tag"));
        assert!(engine.derive_decode().unwrap_err().to_string().contains("duplicate variant tag"));

        let dup_order_collide: DeriveInput = parse_quote! {
            #[strict_type(tags = order)]
            enum DupOrder {
                #[strict_type(tag = 1)]
                First(u8),
                Second(u16),
            }
        };
        let engine = StrictDerive::try_from(dup_order_collide).unwrap();
        assert!(engine.derive_encode().unwrap_err().to_string().contains("duplicate variant tag"));
        assert!(engine.derive_decode().unwrap_err().to_string().contains("duplicate variant tag"));

        // Verify > 256 variants rejected, while 256 variants succeeds and emits const checks
        let vars_257 = (0..257).map(|i| {
            let id = Ident::new(&format!("V{i}"), Span::call_site());
            quote! { #id(u8) }
        });
        let enum_257: DeriveInput = parse_quote! {
            #[strict_type(tags = order)]
            enum TooManyVariants {
                #( #vars_257 ),*
            }
        };
        let engine = StrictDerive::try_from(enum_257).unwrap();
        assert!(engine.derive_encode().unwrap_err().to_string().contains("more than 256"));
        assert!(engine.derive_decode().unwrap_err().to_string().contains("more than 256"));

        let vars_256 = (0..256).map(|i| {
            let id = Ident::new(&format!("V{i}"), Span::call_site());
            quote! { #id(u8) }
        });
        let enum_256: DeriveInput = parse_quote! {
            #[strict_type(tags = order)]
            enum MaxVariants {
                #( #vars_256 ),*
            }
        };
        let engine = StrictDerive::try_from(enum_256).unwrap();
        let encoded_ts = engine.derive_encode().unwrap().to_string();
        assert!(!encoded_ts.contains("const _ : ()"));
        let decoded_ts = engine.derive_decode().unwrap().to_string();
        assert!(!decoded_ts.contains("const _ : ()"));

        // Primitive enums still emit compile-time discriminant checks
        let prim_enum: DeriveInput = parse_quote! {
            #[strict_type(tags = repr)]
            #[repr(u8)]
            enum PrimCheck {
                A = 0,
                B = 1,
            }
        };
        let prim_engine = StrictDerive::try_from(prim_enum).unwrap();
        assert!(prim_engine.derive_encode().unwrap().to_string().contains("const _ : ()"));
        assert!(prim_engine.derive_decode().unwrap().to_string().contains("const _ : ()"));
    }

    #[test]
    fn reject_removed_or_conflicting_attributes() {
        let removed_with: DeriveInput = parse_quote! {
            #[strict_type(lib = "TestLib", with = custom_mod)]
            struct Unsupported(u8);
        };
        assert!(StrictDerive::try_from(removed_with).is_err());

        let tags_on_struct: DeriveInput = parse_quote! {
            #[strict_type(tags = order)]
            struct TagsOnStruct(u8);
        };
        assert!(StrictDerive::try_from(tags_on_struct).is_err());

        let tuple_field_rename: DeriveInput = parse_quote! {
            struct BadTupleRename(#[strict_type(rename = "bad")] u8);
        };
        assert!(StrictDerive::try_from(tuple_field_rename).is_err());

        let conflicting_tags: DeriveInput = parse_quote! {
            #[strict_type(tags = order)]
            #[strict_encoding(tags = custom)]
            enum ConflictTags {
                #[strict_type(tag = 1)]
                A(u8),
            }
        };
        assert!(StrictDerive::try_from(conflicting_tags)
            .err()
            .unwrap()
            .to_string()
            .contains("duplicate `tags`"));

        let conflicting_var_tag: DeriveInput = parse_quote! {
            #[strict_type(tags = custom)]
            enum ConflictVarTag {
                #[strict_type(tag = 1)]
                #[strict_encoding(tag = 2)]
                A(u8),
            }
        };
        assert!(StrictDerive::try_from(conflicting_var_tag)
            .err()
            .unwrap()
            .to_string()
            .contains("duplicate `tag`"));
    }

    #[test]
    fn attribute_coexistence_and_crate_override() {
        let full_coexistence: DeriveInput = parse_quote! {
            #[strict_type(
                lib = "TestLib",
                crate = custom_types_crate,
                rename = "CustomUnion",
                dumb = MyUnion::Empty,
                tags = custom,
                into_u8,
                try_from_u8
            )]
            #[strict_encoding(crate = custom_encoding_crate)]
            enum MyUnion {
                #[strict_type(tag = 0x10, rename = "none", dumb)]
                Empty,
                #[strict_type(tag = 0x20, rename = "named")]
                Named {
                    #[strict_type(rename = "firstField", dumb = 42)]
                    first_field: u8,
                    #[strict_type(skip)]
                    skipped_field: u16,
                },
            }
        };
        let engine = StrictDerive::try_from(full_coexistence).unwrap();
        let enc = engine.derive_encode().unwrap().to_string();
        let dec = engine.derive_decode().unwrap().to_string();
        assert!(enc.contains("custom_encoding_crate :: StrictEncode"));
        assert!(!enc.contains("custom_types_crate"));
        assert!(dec.contains("custom_encoding_crate :: StrictDecode"));

        let bare_crate_st: DeriveInput = parse_quote! {
            #[strict_type(lib = "TestLib", crate)]
            struct BareCrateSt(u8);
        };
        let engine = StrictDerive::try_from(bare_crate_st).unwrap();
        assert!(engine.derive_encode().unwrap().to_string().contains("crate :: StrictEncode"));
        assert!(engine.derive_decode().unwrap().to_string().contains("crate :: StrictDecode"));

        let bare_crate_se: DeriveInput = parse_quote! {
            #[strict_encoding(crate)]
            struct BareCrateSe(u8);
        };
        let engine = StrictDerive::try_from(bare_crate_se).unwrap();
        assert!(engine.derive_encode().unwrap().to_string().contains("crate :: StrictEncode"));

        let bad_crate: DeriveInput = parse_quote! {
            #[strict_type(crate = 123)]
            struct InvalidCrate(u8);
        };
        assert!(StrictDerive::try_from(bad_crate)
            .err()
            .unwrap()
            .to_string()
            .contains("expected a path"));
    }

    #[test]
    fn serialize_and_deserialize_max_len_validation_and_formatting() {
        let missing_max_len: DeriveInput = parse_quote! {
            struct NoMaxLen(u8);
        };
        let engine = StrictDerive::try_from(missing_max_len).unwrap();
        assert!(engine.derive_serialize().unwrap_err().to_string().contains("`max_len`"));
        assert!(engine.derive_deserialize().unwrap_err().to_string().contains("`max_len`"));

        let unit_struct: DeriveInput = parse_quote! {
            #[strict_type(max_len = 8)]
            struct UnitMaxLen;
        };
        let engine = StrictDerive::try_from(unit_struct).unwrap();
        assert!(engine.derive_serialize().unwrap_err().to_string().contains("unit types"));
        assert!(engine.derive_deserialize().unwrap_err().to_string().contains("unit types"));

        let empty_braced: DeriveInput = parse_quote! {
            #[strict_type(max_len = 8)]
            struct EmptyBracedMaxLen {}
        };
        let engine = StrictDerive::try_from(empty_braced).unwrap();
        assert!(engine.derive_serialize().unwrap_err().to_string().contains("non-skipped field"));
        assert!(engine.derive_deserialize().unwrap_err().to_string().contains("non-skipped field"));

        let all_skipped: DeriveInput = parse_quote! {
            #[strict_type(max_len = 8)]
            struct AllSkippedMaxLen(#[strict_type(skip)] u8);
        };
        let engine = StrictDerive::try_from(all_skipped).unwrap();
        assert!(engine.derive_serialize().unwrap_err().to_string().contains("non-skipped field"));
        assert!(engine.derive_deserialize().unwrap_err().to_string().contains("non-skipped field"));

        let c_union: DeriveInput = parse_quote! {
            #[strict_type(max_len = 8)]
            union UnionMaxLen {
                a: u8,
                b: u16,
            }
        };
        let engine = StrictDerive::try_from(c_union).unwrap();
        assert!(engine.derive_serialize().unwrap_err().to_string().contains("unions"));
        assert!(engine.derive_deserialize().unwrap_err().to_string().contains("unions"));

        let empty_enum: DeriveInput = parse_quote! {
            #[strict_type(tags = repr, max_len = 8)]
            enum EmptyEnumMaxLen {}
        };
        let engine = StrictDerive::try_from(empty_enum).unwrap();
        assert!(engine.derive_serialize().unwrap_err().to_string().contains("uninhabited enums"));
        assert!(engine.derive_deserialize().unwrap_err().to_string().contains("uninhabited enums"));

        let dup_max_len: DeriveInput = parse_quote! {
            #[strict_type(max_len = 16)]
            #[strict_encoding(max_len = 32)]
            struct DupMaxLen(u8);
        };
        assert!(StrictDerive::try_from(dup_max_len)
            .err()
            .unwrap()
            .to_string()
            .contains("duplicate `max_len`"));

        let bad_str_max_len: DeriveInput = parse_quote! {
            #[strict_type(max_len = "16")]
            struct StrMaxLen(u8);
        };
        assert!(StrictDerive::try_from(bad_str_max_len)
            .err()
            .unwrap()
            .to_string()
            .contains("invalid `max_len`"));

        let neg_max_len: DeriveInput = parse_quote! {
            #[strict_type(max_len = -1)]
            struct NegMaxLen(u8);
        };
        assert!(StrictDerive::try_from(neg_max_len)
            .err()
            .unwrap()
            .to_string()
            .contains("cannot be negative"));

        let neg_expr_max_len: DeriveInput = parse_quote! {
            #[strict_type(max_len = -BOUND)]
            struct NegExprMaxLen(u8);
        };
        assert!(StrictDerive::try_from(neg_expr_max_len)
            .err()
            .unwrap()
            .to_string()
            .contains("cannot be negative"));

        let bad_suffix_max_len: DeriveInput = parse_quote! {
            #[strict_type(max_len = 16u8)]
            struct BadSuffixMaxLen(u8);
        };
        assert!(StrictDerive::try_from(bad_suffix_max_len)
            .err()
            .unwrap()
            .to_string()
            .contains("must have type `usize`"));

        let overflow_max_len: DeriveInput = parse_quote! {
            #[strict_type(max_len = 0x1_0000_0000_0000_0000)]
            struct OverflowMaxLen(u8);
        };
        assert!(StrictDerive::try_from(overflow_max_len)
            .err()
            .unwrap()
            .to_string()
            .contains("u64::MAX"));

        let field_max_len: DeriveInput = parse_quote! {
            struct FieldMaxLen(#[strict_type(max_len = 8)] u8);
        };
        assert!(StrictDerive::try_from(field_max_len).is_err());

        // Unbraced literal and single-ident constant (avoids `unused_braces`)
        let lit_max_len: DeriveInput = parse_quote! {
            #[strict_type(max_len = 256)]
            struct LitMaxLen(u8);
        };
        let engine = StrictDerive::try_from(lit_max_len).unwrap();
        assert!(engine.derive_serialize().unwrap().to_string().contains("MaxLen < 256 >"));

        let ident_max_len: DeriveInput = parse_quote! {
            #[strict_encoding(max_len = U24MAX)]
            struct IdentMaxLen(u8);
        };
        let engine = StrictDerive::try_from(ident_max_len).unwrap();
        assert!(engine.derive_serialize().unwrap().to_string().contains("MaxLen < U24MAX >"));

        // Braced multi-segment path and const expression, single-braced block expression
        let path_max_len: DeriveInput = parse_quote! {
            #[strict_type(max_len = amplify::confined::U24MAX)]
            struct PathMaxLen(u8);
        };
        let engine = StrictDerive::try_from(path_max_len).unwrap();
        assert!(engine
            .derive_serialize()
            .unwrap()
            .to_string()
            .contains("MaxLen < { amplify :: confined :: U24MAX } >"));

        let expr_max_len: DeriveInput = parse_quote! {
            #[strict_type(max_len = 64 * 1024)]
            struct ExprMaxLen(u8);
        };
        let engine = StrictDerive::try_from(expr_max_len).unwrap();
        assert!(engine
            .derive_serialize()
            .unwrap()
            .to_string()
            .contains("MaxLen < { 64 * 1024 } >"));

        let block_max_len: DeriveInput = parse_quote! {
            #[strict_type(max_len = { 64 * 1024 })]
            struct BlockMaxLen(u8);
        };
        let engine = StrictDerive::try_from(block_max_len).unwrap();
        let ser_ts = engine.derive_serialize().unwrap().to_string();
        assert!(ser_ts.contains("MaxLen < { 64 * 1024 } >"));
        assert!(!ser_ts.contains("{ {"));

        // Generic bounds inference for StrictSerialize and StrictDeserialize
        let generic_skip: DeriveInput = parse_quote! {
            #[strict_encoding(crate = custom_se, max_len = 128)]
            struct GenericPacket<A, B>(
                A,
                #[strict_type(skip)] B,
                #[strict_type(skip)] HeaplessVec<A, 4, 0, 4>,
            );
        };
        let engine = StrictDerive::try_from(generic_skip).unwrap();
        let ser_ts = engine.derive_serialize().unwrap().to_string();
        let deser_ts = engine.derive_deserialize().unwrap().to_string();
        assert!(ser_ts.contains("A : custom_se :: StrictEncode"));
        assert!(!ser_ts.contains("B :"));
        assert!(deser_ts.contains("A : custom_se :: StrictEncode + custom_se :: StrictDecode"));
        assert!(!deser_ts.contains("A : :: core :: default :: Default"));
        assert!(deser_ts.contains("B : :: core :: default :: Default"));

        // Repeated associated types are deduplicated in inferred `where` predicates
        let dup_assoc: DeriveInput = parse_quote! {
            #[strict_type(max_len = 64)]
            struct DupAssoc<T: Iterator>(T::Item, T::Item);
        };
        let assoc_engine = StrictDerive::try_from(dup_assoc).unwrap();
        let enc_assoc = assoc_engine.derive_encode().unwrap().to_string();
        assert_eq!(enc_assoc.matches("T :: Item : strict_encoding :: StrictEncode").count(), 1);
    }
}
