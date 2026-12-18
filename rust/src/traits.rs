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

//! Core strict encoding and decoding traits for deterministic confined binary serialization.

use alloc::vec::Vec;
use core::marker::PhantomData;
use core::mem::size_of;

use amplify::confined::{self, Confined, U24MAX};
use amplify::io::IoError;
#[cfg(feature = "std")]
use amplify::io::{ConfinedReader, ConfinedWriter, StdIo};
use amplify::num::u24;

use crate::{
    DecodeError, DecodeRawLe, DeserializeError, SerializeError, StrictReader, StrictWriter,
};

pub trait WriteRaw {
    fn write_raw<const MAX_LEN: usize>(&mut self, bytes: impl AsRef<[u8]>) -> Result<(), IoError>;

    #[inline]
    fn write_raw_array<const LEN: usize>(&mut self, raw: [u8; LEN]) -> Result<(), IoError> {
        self.write_raw::<LEN>(raw)
    }

    #[inline]
    fn write_raw_len<const MAX_LEN: usize>(&mut self, len: usize) -> Result<(), IoError> {
        match MAX_LEN {
            tiny if tiny <= u8::MAX as usize => self.write_raw_array((len as u8).to_le_bytes()),
            small if small <= u16::MAX as usize => self.write_raw_array((len as u16).to_le_bytes()),
            medium if medium <= U24MAX => {
                self.write_raw_array((u24::with(len as u32)).to_le_bytes())
            }
            large if large <= u32::MAX as usize => self.write_raw_array((len as u32).to_le_bytes()),
            huge if huge <= u64::MAX as usize => self.write_raw_array((len as u64).to_le_bytes()),
            _ => unreachable!("confined collections larger than u64::MAX must not exist"),
        }
    }
}

impl<T: WriteRaw> WriteRaw for &mut T {
    #[inline]
    fn write_raw<const MAX_LEN: usize>(&mut self, bytes: impl AsRef<[u8]>) -> Result<(), IoError> {
        (*self).write_raw::<MAX_LEN>(bytes)
    }

    #[inline]
    fn write_raw_array<const LEN: usize>(&mut self, raw: [u8; LEN]) -> Result<(), IoError> {
        (*self).write_raw_array::<LEN>(raw)
    }
}

pub trait ReadRaw {
    fn read_raw<const MAX_LEN: usize>(&mut self, len: usize) -> Result<Vec<u8>, IoError>;

    fn read_raw_array<const LEN: usize>(&mut self) -> Result<[u8; LEN], IoError>;

    #[inline]
    fn read_raw_len<const MAX_LEN: usize>(&mut self) -> Result<usize, DecodeError> {
        let len = match MAX_LEN {
            tiny if tiny <= u8::MAX as usize => u8::decode_raw_le(self)? as usize,
            small if small <= u16::MAX as usize => u16::decode_raw_le(self)? as usize,
            medium if medium <= U24MAX => u24::decode_raw_le(self)?.to_u32() as usize,
            large if large <= u32::MAX as usize => u32::decode_raw_le(self)? as usize,
            huge if huge <= u64::MAX as usize => u64::decode_raw_le(self)? as usize,
            _ => unreachable!("confined collections larger than u64::MAX must not exist"),
        };
        if len > MAX_LEN {
            return Err(confined::Error::Oversize {
                len,
                max_len: MAX_LEN,
            }
            .into());
        }
        Ok(len)
    }
}

impl<T: ReadRaw> ReadRaw for &mut T {
    #[inline]
    fn read_raw<const MAX_LEN: usize>(&mut self, len: usize) -> Result<Vec<u8>, IoError> {
        (*self).read_raw::<MAX_LEN>(len)
    }

    #[inline]
    fn read_raw_array<const LEN: usize>(&mut self) -> Result<[u8; LEN], IoError> {
        (*self).read_raw_array::<LEN>()
    }
}

pub trait StrictEncode {
    fn strict_encode<W: WriteRaw>(&self, writer: W) -> Result<W, IoError>;

    #[inline]
    fn strict_write(&self, writer: impl WriteRaw) -> Result<(), IoError> {
        self.strict_encode(StrictWriter::with(writer)).map(|_| ())
    }

    #[doc(hidden)]
    #[inline]
    fn strict_encode_slice<W: WriteRaw, const MAX_LEN: usize>(
        slice: &[Self],
        mut writer: W,
    ) -> Result<W, IoError>
    where
        Self: Sized,
    {
        for item in slice {
            writer = item.strict_encode(writer)?;
        }
        Ok(writer)
    }
}

pub trait StrictDecode: Sized {
    fn strict_decode(reader: &mut impl ReadRaw) -> Result<Self, DecodeError>;

    #[inline]
    fn strict_read(reader: impl ReadRaw) -> Result<Self, DecodeError> {
        let mut r = StrictReader::with(reader);
        Self::strict_decode(&mut r)
    }

    #[doc(hidden)]
    #[inline]
    fn strict_decode_array<const LEN: usize>(
        reader: &mut impl ReadRaw,
    ) -> Result<[Self; LEN], DecodeError> {
        let vec = Self::strict_decode_vec::<LEN>(reader, LEN)?;
        Ok(<[Self; LEN]>::try_from(vec).unwrap_or_else(|_| unreachable!()))
    }

    #[doc(hidden)]
    #[inline]
    fn strict_decode_vec<const MAX_LEN: usize>(
        reader: &mut impl ReadRaw,
        len: usize,
    ) -> Result<Vec<Self>, DecodeError> {
        let max_prealloc = match size_of::<Self>() {
            0 => 0,
            sz => (64 * 1024 / sz).max(1),
        };
        let mut col = Vec::with_capacity(len.min(max_prealloc));
        for _ in 0..len {
            col.push(Self::strict_decode(reader)?);
        }
        Ok(col)
    }
}

impl<T: StrictEncode + ?Sized> StrictEncode for &T {
    #[inline]
    fn strict_encode<W: WriteRaw>(&self, writer: W) -> Result<W, IoError> {
        (*self).strict_encode(writer)
    }
}

impl<T: ?Sized> StrictEncode for PhantomData<T> {
    #[inline]
    fn strict_encode<W: WriteRaw>(&self, writer: W) -> Result<W, IoError> { Ok(writer) }
}

impl<T: ?Sized> StrictDecode for PhantomData<T> {
    #[inline]
    fn strict_decode(_reader: &mut impl ReadRaw) -> Result<Self, DecodeError> { Ok(PhantomData) }
}

// TODO: Provide max length as a trait-level const
pub trait StrictSerialize: StrictEncode {
    fn strict_serialized_len<const MAX: usize>(&self) -> Result<usize, IoError> {
        let counter = StrictWriter::counter::<MAX>();
        Ok(self.strict_encode(counter)?.unbox().count())
    }

    fn to_strict_serialized<const MAX: usize>(
        &self,
    ) -> Result<Confined<Vec<u8>, 0, MAX>, SerializeError> {
        let ast_data = StrictWriter::in_memory::<MAX>();
        Ok(self.strict_encode(ast_data)?.unbox().into_confined()?)
    }

    #[cfg(feature = "std")]
    fn strict_serialize<const MAX: usize>(
        &self,
        write: impl std::io::Write,
    ) -> Result<(), IoError> {
        let writer = ConfinedWriter::<_, 0, MAX>::new(StdIo::new(write));
        self.strict_write(writer)
    }

    #[cfg(feature = "std")]
    fn strict_serialize_to_file<const MAX: usize>(
        &self,
        path: impl AsRef<std::path::Path>,
    ) -> Result<(), SerializeError> {
        use std::io::Write as _;

        let file = std::fs::File::create(path)?;
        let mut writer = std::io::BufWriter::new(file);
        self.strict_serialize::<MAX>(&mut writer)?;
        writer.flush()?;
        Ok(())
    }
}

pub trait StrictDeserialize: StrictDecode {
    fn from_strict_serialized<const MAX: usize>(
        ast_data: Confined<Vec<u8>, 0, MAX>,
    ) -> Result<Self, DeserializeError> {
        let mut reader = StrictReader::in_memory::<MAX>(ast_data);
        let me = Self::strict_decode(&mut reader)?;
        let cursor = reader.into_cursor();
        if !cursor.is_eof() {
            return Err(DeserializeError::DataNotEntirelyConsumed);
        }
        Ok(me)
    }

    #[cfg(feature = "std")]
    fn strict_deserialize<const MAX: usize>(
        mut read: impl std::io::Read,
    ) -> Result<Self, DeserializeError> {
        let reader = ConfinedReader::<_, 0, MAX>::new(StdIo::new(&mut read));
        let me = Self::strict_read(reader)?;
        match read.read_exact(&mut [0u8; 1]) {
            Err(err) if err.kind() == std::io::ErrorKind::UnexpectedEof => Ok(me),
            Err(err) => Err(err.into()),
            Ok(()) => Err(DeserializeError::DataNotEntirelyConsumed),
        }
    }

    #[cfg(feature = "std")]
    fn strict_deserialize_from_file<const MAX: usize>(
        path: impl AsRef<std::path::Path>,
    ) -> Result<Self, DeserializeError> {
        let file = std::fs::File::open(path)?;
        let reader = std::io::BufReader::new(file);
        Self::strict_deserialize::<MAX>(reader)
    }
}
