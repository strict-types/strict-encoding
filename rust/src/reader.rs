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

use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;

use crate::{
    DecodeError, FieldName, ReadError, ReadRaw, ReadStruct, ReadTuple, ReadUnion, StrictDecode,
    StrictEnum, StrictStruct, StrictSum, StrictTuple, StrictUnion, TypedRead, VariantName,
};

/// In-memory byte cursor usable in `no_std` environments.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Cursor<T> {
    inner: T,
    pos: usize,
}

impl<T> Cursor<T> {
    pub const fn new(inner: T) -> Self { Self { inner, pos: 0 } }

    pub fn into_inner(self) -> T { self.inner }

    pub const fn get_ref(&self) -> &T { &self.inner }

    pub fn get_mut(&mut self) -> &mut T { &mut self.inner }

    pub const fn position(&self) -> u64 { self.pos as u64 }

    pub fn set_position(&mut self, pos: u64) { self.pos = pos as usize; }
}

impl<T: AsRef<[u8]>> Cursor<T> {
    pub fn is_eof(&self) -> bool { self.pos >= self.inner.as_ref().len() }

    pub fn remaining_slice(&self) -> &[u8] {
        let slice = self.inner.as_ref();
        &slice[self.pos.min(slice.len())..]
    }

    #[cfg(not(feature = "std"))]
    fn read_exact_slice(&mut self, buf: &mut [u8]) -> Result<(), ReadError> {
        let rem = self.remaining_slice();
        if rem.len() < buf.len() {
            return Err(ReadError::UnexpectedEof);
        }
        buf.copy_from_slice(&rem[..buf.len()]);
        self.pos += buf.len();
        Ok(())
    }
}

#[cfg(feature = "std")]
impl<T: AsRef<[u8]>> std::io::Read for Cursor<T> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let rem = self.remaining_slice();
        let n = buf.len().min(rem.len());
        buf[..n].copy_from_slice(&rem[..n]);
        self.pos += n;
        Ok(n)
    }
}

#[cfg(feature = "std")]
impl<T: AsRef<[u8]>> std::io::BufRead for Cursor<T> {
    fn fill_buf(&mut self) -> std::io::Result<&[u8]> { Ok(self.remaining_slice()) }

    fn consume(&mut self, amt: usize) {
        let len = self.inner.as_ref().len();
        self.pos = self.pos.saturating_add(amt).min(len);
    }
}

/// A simple way to count bytes read through a reader.
#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Default, Debug)]
pub struct ReadCounter {
    /// Count of bytes which passed through this reader
    pub count: usize,
}

#[cfg(feature = "std")]
impl std::io::Read for ReadCounter {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let count = buf.len();
        self.count += count;
        Ok(count)
    }
}

#[derive(Clone, Debug)]
pub struct ConfinedReader<R> {
    count: usize,
    limit: usize,
    reader: R,
}

impl<R> From<R> for ConfinedReader<R> {
    fn from(reader: R) -> Self {
        Self {
            count: 0,
            limit: usize::MAX,
            reader,
        }
    }
}

impl<R> ConfinedReader<R> {
    pub fn with(limit: usize, reader: R) -> Self {
        Self {
            count: 0,
            limit,
            reader,
        }
    }

    pub fn count(&self) -> usize { self.count }

    pub fn unconfine(self) -> R { self.reader }
}

#[cfg(feature = "std")]
impl<R: std::io::Read> std::io::Read for ConfinedReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let len = self.reader.read(buf)?;
        match self.count.checked_add(len) {
            None => return Err(std::io::ErrorKind::OutOfMemory.into()),
            Some(len) if len > self.limit => return Err(std::io::ErrorKind::InvalidInput.into()),
            Some(len) => self.count = len,
        };
        Ok(len)
    }
}

#[derive(Clone, Debug)]
pub struct StreamReader<R>(ConfinedReader<R>);

impl<R> StreamReader<R> {
    pub fn new<const MAX: usize>(inner: R) -> Self { Self(ConfinedReader::with(MAX, inner)) }
    pub fn count(&self) -> usize { self.0.count() }
    pub fn unconfine(self) -> R { self.0.unconfine() }
}

impl<T: AsRef<[u8]>> StreamReader<Cursor<T>> {
    pub fn cursor<const MAX: usize>(inner: T) -> Self {
        Self(ConfinedReader::with(MAX, Cursor::new(inner)))
    }
    pub fn in_memory<const MAX: usize>(data: T) -> Self { Self::new::<MAX>(Cursor::new(data)) }
    pub fn into_cursor(self) -> Cursor<T> { self.0.unconfine() }
}

impl StreamReader<ReadCounter> {
    pub fn counter<const MAX: usize>() -> Self { Self::new::<MAX>(ReadCounter::default()) }
}

#[cfg(not(feature = "std"))]
impl<T: AsRef<[u8]>> ReadRaw for StreamReader<Cursor<T>> {
    fn read_raw<const MAX_LEN: usize>(&mut self, len: usize) -> Result<Vec<u8>, ReadError> {
        if len > self.0.limit - self.0.count {
            return Err(ReadError::MaxLengthExceeded(self.0.limit));
        }
        let mut buf = vec![0u8; len];
        self.0.reader.read_exact_slice(&mut buf)?;
        self.0.count += len;
        Ok(buf)
    }

    fn read_raw_array<const LEN: usize>(&mut self) -> Result<[u8; LEN], ReadError> {
        if LEN > self.0.limit - self.0.count {
            return Err(ReadError::MaxLengthExceeded(self.0.limit));
        }
        let mut buf = [0u8; LEN];
        self.0.reader.read_exact_slice(&mut buf)?;
        self.0.count += LEN;
        Ok(buf)
    }
}

#[cfg(not(feature = "std"))]
impl ReadRaw for StreamReader<ReadCounter> {
    fn read_raw<const MAX_LEN: usize>(&mut self, len: usize) -> Result<Vec<u8>, ReadError> {
        if len > self.0.limit - self.0.count {
            return Err(ReadError::MaxLengthExceeded(self.0.limit));
        }
        self.0.reader.count += len;
        self.0.count += len;
        Ok(vec![0u8; len])
    }

    fn read_raw_array<const LEN: usize>(&mut self) -> Result<[u8; LEN], ReadError> {
        if LEN > self.0.limit - self.0.count {
            return Err(ReadError::MaxLengthExceeded(self.0.limit));
        }
        self.0.reader.count += LEN;
        self.0.count += LEN;
        Ok([0u8; LEN])
    }
}

#[cfg(feature = "std")]
impl<R: std::io::Read> ReadRaw for StreamReader<R> {
    fn read_raw<const MAX_LEN: usize>(&mut self, len: usize) -> Result<Vec<u8>, ReadError> {
        use std::io::Read;
        if len > self.0.limit - self.0.count {
            return Err(ReadError::MaxLengthExceeded(self.0.limit));
        }
        let mut buf = vec![0u8; len];
        self.0.read_exact(&mut buf)?;
        Ok(buf)
    }

    fn read_raw_array<const LEN: usize>(&mut self) -> Result<[u8; LEN], ReadError> {
        use std::io::Read;
        if LEN > self.0.limit - self.0.count {
            return Err(ReadError::MaxLengthExceeded(self.0.limit));
        }
        let mut buf = [0u8; LEN];
        self.0.read_exact(&mut buf)?;
        Ok(buf)
    }
}

#[derive(Clone, Debug, From)]
pub struct StrictReader<R: ReadRaw>(R);

impl<T: AsRef<[u8]>> StrictReader<StreamReader<Cursor<T>>> {
    pub fn in_memory<const MAX: usize>(data: T) -> Self {
        Self(StreamReader::in_memory::<MAX>(data))
    }
    pub fn into_cursor(self) -> Cursor<T> { self.0.into_cursor() }
}

impl StrictReader<StreamReader<ReadCounter>> {
    pub fn counter<const MAX: usize>() -> Self { Self(StreamReader::counter::<MAX>()) }
}

impl<R: ReadRaw> StrictReader<R> {
    pub fn with(reader: R) -> Self { Self(reader) }

    pub fn unbox(self) -> R { self.0 }
}

impl<R: ReadRaw> TypedRead for StrictReader<R> {
    type TupleReader<'parent>
        = TupleReader<'parent, R>
    where Self: 'parent;
    type StructReader<'parent>
        = StructReader<'parent, R>
    where Self: 'parent;
    type UnionReader = Self;
    type RawReader = R;

    unsafe fn raw_reader(&mut self) -> &mut Self::RawReader { &mut self.0 }

    fn read_union<T: StrictUnion>(
        &mut self,
        inner: impl FnOnce(VariantName, &mut Self::UnionReader) -> Result<T, DecodeError>,
    ) -> Result<T, DecodeError> {
        let name = T::strict_name().unwrap_or_else(|| tn!("__unnamed"));
        let tag = u8::strict_decode(self)?;
        let variant_name = T::variant_name_by_tag(tag)
            .ok_or(DecodeError::UnionTagNotKnown(name.to_string(), tag))?;
        inner(variant_name, self)
    }

    fn read_enum<T: StrictEnum>(&mut self) -> Result<T, DecodeError>
    where u8: From<T> {
        let name = T::strict_name().unwrap_or_else(|| tn!("__unnamed"));
        let tag = u8::strict_decode(self)?;
        T::try_from(tag).map_err(|_| DecodeError::EnumTagNotKnown(name.to_string(), tag))
    }

    fn read_tuple<'parent, 'me, T: StrictTuple>(
        &'me mut self,
        inner: impl FnOnce(&mut Self::TupleReader<'parent>) -> Result<T, DecodeError>,
    ) -> Result<T, DecodeError>
    where
        Self: 'parent,
        'me: 'parent,
    {
        let name = T::strict_name().unwrap_or_else(|| tn!("__unnamed"));
        let mut reader = TupleReader {
            read_fields: 0,
            parent: self,
        };
        let res = inner(&mut reader)?;
        assert_ne!(reader.read_fields, 0, "you forget to read fields for a tuple {}", name);
        assert_eq!(
            reader.read_fields,
            T::FIELD_COUNT,
            "the number of fields read for a tuple {} doesn't match type declaration",
            name
        );
        Ok(res)
    }

    fn read_struct<'parent, 'me, T: StrictStruct>(
        &'me mut self,
        inner: impl FnOnce(&mut Self::StructReader<'parent>) -> Result<T, DecodeError>,
    ) -> Result<T, DecodeError>
    where
        Self: 'parent,
        'me: 'parent,
    {
        let name = T::strict_name().unwrap_or_else(|| tn!("__unnamed"));
        let mut reader = StructReader {
            named_fields: empty!(),
            parent: self,
        };
        let res = inner(&mut reader)?;
        assert!(!reader.named_fields.is_empty(), "you forget to read fields for a tuple {}", name);

        for field in T::ALL_FIELDS {
            let pos = reader
                .named_fields
                .iter()
                .position(|f| f.as_str() == *field)
                .unwrap_or_else(|| panic!("field {} is not read for {}", field, name));
            reader.named_fields.remove(pos);
        }
        assert!(reader.named_fields.is_empty(), "excessive fields are read for {}", name);
        Ok(res)
    }
}

#[derive(Debug)]
pub struct TupleReader<'parent, R: ReadRaw> {
    read_fields: u8,
    parent: &'parent mut StrictReader<R>,
}

impl<R: ReadRaw> ReadTuple for TupleReader<'_, R> {
    fn read_field<T: StrictDecode>(&mut self) -> Result<T, DecodeError> {
        self.read_fields += 1;
        T::strict_decode(self.parent)
    }
}

#[derive(Debug)]
pub struct StructReader<'parent, R: ReadRaw> {
    named_fields: Vec<FieldName>,
    parent: &'parent mut StrictReader<R>,
}

impl<R: ReadRaw> ReadStruct for StructReader<'_, R> {
    fn read_field<T: StrictDecode>(&mut self, field: FieldName) -> Result<T, DecodeError> {
        self.named_fields.push(field);
        T::strict_decode(self.parent)
    }
}

impl<R: ReadRaw> ReadUnion for StrictReader<R> {
    type TupleReader<'parent>
        = TupleReader<'parent, R>
    where Self: 'parent;
    type StructReader<'parent>
        = StructReader<'parent, R>
    where Self: 'parent;

    fn read_tuple<'parent, 'me, T: StrictSum>(
        &'me mut self,
        inner: impl FnOnce(&mut Self::TupleReader<'parent>) -> Result<T, DecodeError>,
    ) -> Result<T, DecodeError>
    where
        Self: 'parent,
        'me: 'parent,
    {
        let mut reader = TupleReader {
            read_fields: 0,
            parent: self,
        };
        inner(&mut reader)
    }

    fn read_struct<'parent, 'me, T: StrictSum>(
        &'me mut self,
        inner: impl FnOnce(&mut Self::StructReader<'parent>) -> Result<T, DecodeError>,
    ) -> Result<T, DecodeError>
    where
        Self: 'parent,
        'me: 'parent,
    {
        let mut reader = StructReader {
            named_fields: empty!(),
            parent: self,
        };
        inner(&mut reader)
    }
}
