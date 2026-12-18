// Strict encoding library for deterministic binary serialization.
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
#![cfg_attr(docsrs, feature(doc_cfg))]
#![cfg_attr(not(feature = "std"), no_std)]

//! Deterministic, confined binary serialization ("strict encoding") for consensus-critical and
//! client-side-validated data structures.
//!
//! Strict encoding guarantees a canonical binary wire representation with compile-time collection
//! and stream byte-size bounds (`Confined`, [`StrictWriter`], [`StrictReader`]), `#![no_std]` and
//! allocator-free (`no_alloc`) support by default, and zero `unsafe` code.
//!
//! # Core traits
//!
//! - [`WriteRaw`] and [`ReadRaw`]: low-level byte and length-prefix primitives over confined
//!   writers and readers.
//! - [`StrictEncode`] and [`StrictDecode`]: canonical binary encoding and decoding for primitives,
//!   fixed-size `[T; LEN]` arrays (`1 <= LEN <= 65535`), tuples, `Option<T>`,
//!   [`Confined`](amplify::confined::Confined) collections/strings (`heapless` or `alloc`),
//!   restricted-charset ASCII strings (`alloc`), and user-defined types (via
//!   `#[derive(StrictEncode, StrictDecode)]` when the `derive` feature is enabled).
//! - [`StrictSerialize`] and [`StrictDeserialize`]: whole-object and framed stream serialization
//!   and deserialization over slices, [`amplify_io`] streams, `Confined` byte buffers (`alloc`),
//!   and `std::io` streams (`std`) bounded by [`MaxLen`] at the trait implementation level
//!   (derivable via `#[derive(StrictSerialize, StrictDeserialize)]` with `#[strict_type(max_len =
//!   ...)]` or `#[strict_encoding(max_len = ...)]`), including both EOF-verified whole-stream
//!   deserialization ([`DeserializeError::DataNotEntirelyConsumed`]) and self-delimited
//!   continuous-stream decoding.
//!
//! ```compile_fail
//! use strict_encoding::{StrictDecode, StrictReader};
//!
//! // Zero-length fixed arrays `[T; 0]` are rejected at compile time.
//! let mut reader = StrictReader::in_memory::<8>([]);
//! let _: [u8; 0] = <[u8; 0]>::strict_decode(&mut reader).unwrap();
//! ```

#[cfg(feature = "alloc")]
extern crate alloc;
extern crate core;

#[macro_use]
extern crate amplify;

#[cfg(feature = "derive")]
pub use strict_encoding_derive::{
    self as derive, StrictDecode, StrictDeserialize, StrictEncode, StrictSerialize,
};

mod embedded;
mod error;
mod reader;
pub mod traits;
mod writer;
#[cfg(test)]
pub(crate) mod test;

pub use amplify::ascii::{AsciiChar, AsciiCharset, AsciiError, AsciiStr, InvalidAsciiChar};
#[cfg(feature = "alloc")]
pub use amplify::ascii::{AsciiString, FromAsciiError};
pub use amplify::astr;
#[cfg(feature = "alloc")]
pub use amplify::confined::{ConfinedAscii, ConfinedAsciiError};
#[cfg(feature = "std")]
pub use amplify_io::StdIo;
pub use amplify_io::{self, Cursor, ErrorKind, IoError, IoPair, NullIo, ReadCounter, WriteCounter};
pub use confined_io::{
    self, ConfinedIo, ConfinedIoError, ConfinedReader, ConfinedWriter, UnfinishedIoError,
};
pub use embedded::DecodeRawLe;
pub use error::{DecodeError, DeserializeError, SerializeError};
pub use reader::StrictReader;
pub use traits::*;
pub use writer::StrictWriter;
