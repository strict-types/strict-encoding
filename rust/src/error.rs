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
use core::ops::Range;

use amplify::confined;
use amplify::io::{ConfinedIoError, ErrorKind, IoError, UnfinishedIoError};

#[derive(Clone, Eq, PartialEq, Hash, Debug, Display, Error)]
#[display(doc_comments)]
pub enum ReadError {
    /// unexpected end of input stream
    UnexpectedEof,

    /// attempt to read more than allowed {0} bytes
    MaxLengthExceeded(usize),

    #[display(inner)]
    Io(IoError),
}

impl From<IoError> for ReadError {
    fn from(err: IoError) -> Self {
        if let Some(ConfinedIoError::Oversize { max, .. }) =
            ConfinedIoError::from_amplify_error(&err)
        {
            return Self::MaxLengthExceeded(max);
        }
        if err.kind() == ErrorKind::UnexpectedEof {
            Self::UnexpectedEof
        } else {
            Self::Io(err)
        }
    }
}

#[cfg(feature = "std")]
impl From<std::io::Error> for ReadError {
    fn from(err: std::io::Error) -> Self { Self::from(IoError::from(err)) }
}

#[derive(Clone, Eq, PartialEq, Hash, Debug, Display, Error)]
#[display(doc_comments)]
pub enum WriteError {
    /// attempt to write more than allowed {0} bytes
    MaxLengthExceeded(usize),

    #[display(inner)]
    Io(IoError),
}

impl From<IoError> for WriteError {
    fn from(err: IoError) -> Self {
        if let Some(ConfinedIoError::Oversize { max, .. }) =
            ConfinedIoError::from_amplify_error(&err)
        {
            return Self::MaxLengthExceeded(max);
        }
        Self::Io(err)
    }
}

#[cfg(feature = "std")]
impl From<std::io::Error> for WriteError {
    fn from(err: std::io::Error) -> Self { Self::from(IoError::from(err)) }
}

#[derive(Clone, Eq, PartialEq, Debug, Display, Error, From)]
#[display(doc_comments)]
pub enum DecodeError {
    #[display(inner)]
    #[from]
    #[from(IoError)]
    #[cfg_attr(feature = "std", from(std::io::Error))]
    Read(ReadError),

    /// confinement requirements are not satisfied. Specifically, {0}
    #[from]
    Confinement(confined::Error),

    /// non-zero natural number can't have a value equal to zero.
    ZeroNatural,

    /// string data are not in valid UTF-8 encoding.\nDetails: {0}
    #[from]
    Utf8(FromUtf8Error),

    /// string data are not in valid UTF-8 encoding.\nDetails: {0}
    #[from]
    Ascii(amplify::ascii::AsAsciiStrError),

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

    /// decoding resulted in value `{2}` for type `{0}` that exceeds the
    /// supported range {1:#?}
    ValueOutOfRange(String, Range<u128>, u128),

    /// encoded values are not deterministically ordered within a set
    BrokenSetOrder,

    /// encoded map has wrong order of keys
    BrokenMapOrder,

    /// data integrity problem during strict decoding operation.\nDetails: {0}
    DataIntegrityError(String),
}

#[derive(Clone, Eq, PartialEq, Debug, Display, Error, From)]
#[display(doc_comments)]
pub enum SerializeError {
    #[display(inner)]
    #[from]
    #[from(IoError)]
    #[cfg_attr(feature = "std", from(std::io::Error))]
    Write(WriteError),

    /// confinement requirements are not satisfied. Specifically, {0}
    #[from]
    Confinement(confined::Error),
}

impl<S> From<UnfinishedIoError<S>> for SerializeError {
    fn from(err: UnfinishedIoError<S>) -> Self { Self::Confinement(err.into()) }
}

#[derive(Clone, Eq, PartialEq, Debug, Display, Error, From)]
#[display(doc_comments)]
pub enum DeserializeError {
    #[display(inner)]
    #[from]
    #[from(ReadError)]
    #[from(IoError)]
    #[cfg_attr(feature = "std", from(std::io::Error))]
    Decode(DecodeError),

    /// data are not entirely consumed during strict deserialize operation
    DataNotEntirelyConsumed,
}
