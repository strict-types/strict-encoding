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

use alloc::string::{String, ToString};
use alloc::vec::Vec;

use amplify::io::traits::Read;
use amplify::io::{
    ConfinedIoError, ConfinedReader, Cursor, ErrorKind, IoError, ReadCounter, Repeat,
};

use crate::{
    DecodeError, FieldName, ReadRaw, ReadStruct, ReadTuple, ReadUnion, StrictDecode, StrictEnum,
    StrictStruct, StrictSum, StrictTuple, StrictType, StrictUnion, TypedRead, VariantName,
};

#[cold]
fn strict_type_label<T: StrictType>() -> String {
    T::strict_name().map(|n| n.to_string()).unwrap_or_else(|| s!("__unnamed"))
}

impl<R: Read, const MIN: usize, const MAX: usize> ReadRaw for ConfinedReader<R, MIN, MAX> {
    #[inline]
    fn read_raw<const MAX_LEN: usize>(&mut self, len: usize) -> Result<Vec<u8>, IoError> {
        if len > self.remaining() {
            return Err(ConfinedIoError::Oversize {
                count: self.count().saturating_add(len),
                max: MAX,
            }
            .into());
        }
        let mut buf = Vec::new();
        buf.try_reserve_exact(len).map_err(|_| IoError::from_kind(ErrorKind::OutOfMemory))?;
        buf.resize(len, 0);
        self.read_exact(&mut buf)?;
        Ok(buf)
    }

    #[inline]
    fn read_raw_array<const LEN: usize>(&mut self) -> Result<[u8; LEN], IoError> {
        let mut buf = [0u8; LEN];
        self.read_exact(&mut buf)?;
        Ok(buf)
    }
}

#[derive(Clone, Debug, From)]
pub struct StrictReader<R: ReadRaw>(R);

impl<T: AsRef<[u8]>> StrictReader<ConfinedReader<Cursor<T>, 0, 0>> {
    #[inline]
    pub fn in_memory<const MAX: usize>(data: T) -> StrictReader<ConfinedReader<Cursor<T>, 0, MAX>> {
        StrictReader(ConfinedReader::cursor(data))
    }
}

impl<T: AsRef<[u8]>, const MAX: usize> StrictReader<ConfinedReader<Cursor<T>, 0, MAX>> {
    #[inline]
    pub fn into_cursor(self) -> Cursor<T> { self.0.release() }
}

impl StrictReader<ConfinedReader<ReadCounter<Repeat>, 0, 0>> {
    #[inline]
    pub fn counter<const MAX: usize>() -> StrictReader<ConfinedReader<ReadCounter<Repeat>, 0, MAX>>
    {
        StrictReader(ConfinedReader::zeros())
    }
}

impl<R: Read> StrictReader<ConfinedReader<R, 0, 0>> {
    #[inline]
    pub fn stream<const MAX: usize>(reader: R) -> StrictReader<ConfinedReader<R, 0, MAX>> {
        StrictReader(ConfinedReader::new(reader))
    }
}

impl<R: ReadRaw> StrictReader<R> {
    #[inline]
    pub fn with(reader: R) -> Self { Self(reader) }

    #[inline]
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

    #[inline]
    fn raw_reader(&mut self) -> &mut Self::RawReader { &mut self.0 }

    #[inline]
    fn read_union<T: StrictUnion>(
        &mut self,
        inner: impl FnOnce(VariantName, &mut Self::UnionReader) -> Result<T, DecodeError>,
    ) -> Result<T, DecodeError> {
        let tag = u8::strict_decode(self)?;
        let variant_name = T::variant_name_by_tag(tag)
            .ok_or_else(|| DecodeError::UnionTagNotKnown(strict_type_label::<T>(), tag))?;
        inner(variant_name, self)
    }

    #[inline]
    fn read_enum<T: StrictEnum>(&mut self) -> Result<T, DecodeError>
    where u8: From<T> {
        let tag = u8::strict_decode(self)?;
        T::try_from(tag).map_err(|_| DecodeError::EnumTagNotKnown(strict_type_label::<T>(), tag))
    }

    #[inline]
    fn read_tuple<'parent, 'me, T: StrictTuple>(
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
        let res = inner(&mut reader)?;
        assert_ne!(
            reader.read_fields,
            0,
            "you forgot to read fields for a tuple {}",
            strict_type_label::<T>()
        );
        assert_eq!(
            reader.read_fields,
            T::FIELD_COUNT,
            "the number of fields read for a tuple {} doesn't match type declaration",
            strict_type_label::<T>()
        );
        Ok(res)
    }

    #[inline]
    fn read_struct<'parent, 'me, T: StrictStruct>(
        &'me mut self,
        inner: impl FnOnce(&mut Self::StructReader<'parent>) -> Result<T, DecodeError>,
    ) -> Result<T, DecodeError>
    where
        Self: 'parent,
        'me: 'parent,
    {
        let mut reader = StructReader {
            expected_fields: Some(T::ALL_FIELDS),
            cursor: 0,
            parent: self,
        };
        let res = inner(&mut reader)?;
        assert_ne!(
            reader.cursor,
            0,
            "you forgot to read fields for a struct {}",
            strict_type_label::<T>()
        );
        assert_eq!(
            reader.cursor,
            T::ALL_FIELDS.len(),
            "not all fields are read for struct {}",
            strict_type_label::<T>()
        );
        Ok(res)
    }
}

#[derive(Debug)]
pub struct TupleReader<'parent, R: ReadRaw> {
    read_fields: u8,
    parent: &'parent mut StrictReader<R>,
}

impl<R: ReadRaw> ReadTuple for TupleReader<'_, R> {
    #[inline]
    fn read_field<T: StrictDecode>(&mut self) -> Result<T, DecodeError> {
        self.read_fields =
            self.read_fields.checked_add(1).expect("tuple cannot contain more than 255 fields");
        T::strict_decode(self.parent)
    }
}

#[derive(Debug)]
pub struct StructReader<'parent, R: ReadRaw> {
    expected_fields: Option<&'static [&'static str]>,
    cursor: usize,
    parent: &'parent mut StrictReader<R>,
}

impl<R: ReadRaw> ReadStruct for StructReader<'_, R> {
    #[inline]
    fn read_field<T: StrictDecode>(&mut self, field: FieldName) -> Result<T, DecodeError> {
        if let Some(fields) = self.expected_fields {
            let expected = fields
                .get(self.cursor)
                .unwrap_or_else(|| panic!("excessive field `{field}` read for struct"));
            assert_eq!(
                field.as_str(),
                *expected,
                "field `{expected}` expected at position {}, but `{field}` was read",
                self.cursor
            );
        }
        self.cursor += 1;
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

    #[inline]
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
        let res = inner(&mut reader)?;
        assert_ne!(
            reader.read_fields,
            0,
            "you forgot to read fields for a tuple variant of {}",
            strict_type_label::<T>()
        );
        Ok(res)
    }

    #[inline]
    fn read_struct<'parent, 'me, T: StrictSum>(
        &'me mut self,
        inner: impl FnOnce(&mut Self::StructReader<'parent>) -> Result<T, DecodeError>,
    ) -> Result<T, DecodeError>
    where
        Self: 'parent,
        'me: 'parent,
    {
        let mut reader = StructReader {
            expected_fields: None,
            cursor: 0,
            parent: self,
        };
        let res = inner(&mut reader)?;
        assert_ne!(
            reader.cursor,
            0,
            "you forgot to read fields for a struct variant of {}",
            strict_type_label::<T>()
        );
        Ok(res)
    }
}
