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

use alloc::string::{FromUtf8Error, String};

use amplify::ascii::AsciiError;
use amplify::confined;
use amplify::io::{ConfinedIoError, IoError, UnfinishedIoError};

/// Errors occurring during strict binary decoding ([`crate::StrictDecode`]).
#[derive(Clone, Eq, PartialEq, Debug, Display, Error, From)]
#[display(doc_comments)]
pub enum DecodeError {
    /// I/O error while reading from the underlying byte source.
    #[display(inner)]
    Io(IoError),

    /// confinement requirements are not satisfied. Specifically, {0}
    #[from]
    Confinement(confined::Error),

    /// non-zero natural number can't have a value equal to zero.
    ZeroNatural,

    /// invalid boolean value `{0}` encountered during decode operation
    InvalidBool(u8),

    /// string data are not in valid UTF-8 encoding.\nDetails: {0}
    #[from]
    Utf8(FromUtf8Error),

    /// string data are not in valid ASCII or restricted charset encoding.\nDetails: {0}
    #[from]
    Ascii(AsciiError),

    /// value occurs multiple times in a set
    RepeatedSetValue,

    /// key occurs multiple times in a map
    RepeatedMapValue,

    /// unsupported value `{1}` for enum `{0}` encountered during decode
    /// operation
    EnumTagNotKnown(String, u8),

    /// unsupported value `{1}` for union `{0}` encountered during decode
    /// operation
    UnionTagNotKnown(String, u8),

    /// encoded values are not deterministically ordered within a set
    BrokenSetOrder,

    /// encoded map has wrong order of keys
    BrokenMapOrder,

    /// data integrity problem during strict decoding operation.\nDetails: {0}
    DataIntegrityError(String),
}

impl From<IoError> for DecodeError {
    fn from(err: IoError) -> Self {
        match ConfinedIoError::from_amplify_error(&err) {
            Some(ConfinedIoError::Oversize { count, max }) => {
                Self::Confinement(confined::Error::Oversize {
                    len: count,
                    max_len: max,
                })
            }
            Some(ConfinedIoError::Undersize { count, min }) => {
                Self::Confinement(confined::Error::Undersize {
                    len: count,
                    min_len: min,
                })
            }
            None => Self::Io(err),
        }
    }
}

#[cfg(feature = "std")]
impl From<std::io::Error> for DecodeError {
    fn from(err: std::io::Error) -> Self { Self::from(IoError::from(err)) }
}

/// Errors occurring during strict binary serialization ([`crate::StrictSerialize`]).
#[derive(Clone, Eq, PartialEq, Debug, Display, Error, From)]
#[display(doc_comments)]
pub enum SerializeError {
    /// I/O error while writing to the underlying byte sink.
    #[display(inner)]
    Io(IoError),

    /// confinement requirements are not satisfied. Specifically, {0}
    #[from]
    Confinement(confined::Error),
}

impl From<IoError> for SerializeError {
    fn from(err: IoError) -> Self {
        match ConfinedIoError::from_amplify_error(&err) {
            Some(ConfinedIoError::Oversize { count, max }) => {
                Self::Confinement(confined::Error::Oversize {
                    len: count,
                    max_len: max,
                })
            }
            Some(ConfinedIoError::Undersize { count, min }) => {
                Self::Confinement(confined::Error::Undersize {
                    len: count,
                    min_len: min,
                })
            }
            None => Self::Io(err),
        }
    }
}

#[cfg(feature = "std")]
impl From<std::io::Error> for SerializeError {
    fn from(err: std::io::Error) -> Self { Self::from(IoError::from(err)) }
}

impl<S> From<UnfinishedIoError<S>> for SerializeError {
    fn from(err: UnfinishedIoError<S>) -> Self { Self::Confinement(err.into()) }
}

/// Errors occurring during whole-object strict deserialization ([`crate::StrictDeserialize`]).
#[derive(Clone, Eq, PartialEq, Debug, Display, Error, From)]
#[display(doc_comments)]
pub enum DeserializeError {
    /// Decoding failure while reading the value.
    #[display(inner)]
    #[from]
    #[from(IoError)]
    #[cfg_attr(feature = "std", from(std::io::Error))]
    Decode(DecodeError),

    /// data are not entirely consumed during strict deserialize operation
    DataNotEntirelyConsumed,
}
