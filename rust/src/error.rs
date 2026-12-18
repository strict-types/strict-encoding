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

#[cfg(feature = "alloc")]
use alloc::string::{FromUtf8Error, String, ToString};
use core::error::Error as CoreError;
use core::str::Utf8Error;

use amplify::ascii::AsciiError;
use amplify::confined;
use amplify_io::IoError;
use confined_io::{ConfinedIoError, UnfinishedIoError};

/// Extracts a [`confined::Error`] from an [`IoError`] when the I/O failure originated from a
/// [`ConfinedIoError`] (`Oversize` or `Undersize`), supporting both typed error payloads (`alloc`)
/// and static error sentinels (`no_alloc`).
#[inline]
pub(crate) fn confined_from_io_error(err: &IoError) -> Option<confined::Error> {
    #[cfg(feature = "alloc")]
    if let Some(cie) = ConfinedIoError::from_amplify_error(err) {
        return Some(cie.into());
    }
    #[cfg(not(feature = "alloc"))]
    {
        if *err == IoError::from(ConfinedIoError::Oversize { count: 1, max: 0 }) {
            return Some(confined::Error::Oversize { len: 1, max_len: 0 });
        }
        if *err == IoError::from(ConfinedIoError::Undersize { count: 0, min: 1 }) {
            return Some(confined::Error::Undersize { len: 0, min_len: 1 });
        }
    }
    None
}

/// Errors occurring during strict binary decoding ([`crate::StrictDecode`]).
#[derive(Clone, Eq, PartialEq, Debug, Display, From)]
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
    Utf8(Utf8Error),

    /// string data are not in valid ASCII or restricted charset encoding.\nDetails: {0}
    #[from]
    Ascii(AsciiError),

    /// value occurs multiple times in a set
    RepeatedSetValue,

    /// key occurs multiple times in a map
    RepeatedMapValue,

    /// unsupported value `{1}` for enum `{0}` encountered during decode
    /// operation
    EnumTagNotKnown(&'static str, u8),

    /// unsupported value `{1}` for union `{0}` encountered during decode
    /// operation
    UnionTagNotKnown(&'static str, u8),

    /// encoded values are not deterministically ordered within a set
    BrokenSetOrder,

    /// encoded map has wrong order of keys
    BrokenMapOrder,

    /// data integrity problem during strict decoding operation.\nDetails: {0}
    DataIntegrityError(&'static str),
}

impl CoreError for DecodeError {
    fn source(&self) -> Option<&(dyn CoreError + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            Self::Confinement(err) => Some(err),
            Self::Utf8(err) => Some(err),
            Self::Ascii(err) => Some(err),
            _ => None,
        }
    }
}

#[cfg(feature = "alloc")]
impl From<DecodeError> for String {
    #[inline]
    fn from(err: DecodeError) -> Self { err.to_string() }
}

#[cfg(feature = "alloc")]
impl From<FromUtf8Error> for DecodeError {
    #[inline]
    fn from(err: FromUtf8Error) -> Self { Self::Utf8(err.utf8_error()) }
}

impl From<IoError> for DecodeError {
    #[inline]
    fn from(err: IoError) -> Self {
        match confined_from_io_error(&err) {
            Some(confined_err) => Self::Confinement(confined_err),
            None => Self::Io(err),
        }
    }
}

#[cfg(feature = "std")]
impl From<std::io::Error> for DecodeError {
    #[inline]
    fn from(err: std::io::Error) -> Self { Self::from(IoError::from(err)) }
}

/// Errors occurring during strict binary serialization ([`crate::StrictSerialize`]).
#[derive(Clone, Eq, PartialEq, Debug, Display, From)]
#[display(doc_comments)]
pub enum SerializeError {
    /// I/O error while writing to the underlying byte sink.
    #[display(inner)]
    Io(IoError),

    /// confinement requirements are not satisfied. Specifically, {0}
    #[from]
    Confinement(confined::Error),
}

impl CoreError for SerializeError {
    fn source(&self) -> Option<&(dyn CoreError + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            Self::Confinement(err) => Some(err),
        }
    }
}

#[cfg(feature = "alloc")]
impl From<SerializeError> for String {
    #[inline]
    fn from(err: SerializeError) -> Self { err.to_string() }
}

impl From<IoError> for SerializeError {
    #[inline]
    fn from(err: IoError) -> Self {
        match confined_from_io_error(&err) {
            Some(confined_err) => Self::Confinement(confined_err),
            None => Self::Io(err),
        }
    }
}

#[cfg(feature = "std")]
impl From<std::io::Error> for SerializeError {
    #[inline]
    fn from(err: std::io::Error) -> Self { Self::from(IoError::from(err)) }
}

impl<S> From<UnfinishedIoError<S>> for SerializeError {
    #[inline]
    fn from(err: UnfinishedIoError<S>) -> Self { Self::Confinement(err.into()) }
}

/// Errors occurring during whole-object strict deserialization ([`crate::StrictDeserialize`]).
#[derive(Clone, Eq, PartialEq, Debug, Display, From)]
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

impl CoreError for DeserializeError {
    fn source(&self) -> Option<&(dyn CoreError + 'static)> {
        match self {
            Self::Decode(err) => Some(err),
            Self::DataNotEntirelyConsumed => None,
        }
    }
}

#[cfg(feature = "alloc")]
impl From<DeserializeError> for String {
    #[inline]
    fn from(err: DeserializeError) -> Self { err.to_string() }
}
