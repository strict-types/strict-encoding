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
    //dead_code,
    //missing_docs
)]
#![cfg_attr(docsrs, feature(doc_cfg))]
#![cfg_attr(not(feature = "std"), no_std)]

extern crate alloc;
extern crate core;

#[macro_use]
extern crate amplify;

#[cfg(feature = "derive")]
pub use strict_encoding_derive::{self as derive, StrictDecode, StrictEncode};

mod embedded;
mod error;
mod reader;
pub mod traits;
mod writer;
#[cfg(test)]
pub(crate) mod test;

pub use amplify::confined::{rstr, CharsetError, InvalidRString, RString, RestrictedCharSet};
pub use amplify::io::IoError;
pub use embedded::DecodeRawLe;
pub use error::{DecodeError, DeserializeError, SerializeError};
pub use reader::StrictReader;
pub use traits::*;
pub use writer::StrictWriter;
