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

use alloc::vec::Vec;

use amplify::confined::U64MAX;
use amplify::io::traits::Write;
use amplify::io::{ConfinedWriter, IoError, NullIo, WriteCounter};

use crate::{
    DefineEnum, DefineStruct, DefineTuple, DefineUnion, FieldName, StrictEncode, StrictEnum,
    StrictStruct, StrictSum, StrictTuple, StrictUnion, TypedParent, TypedWrite, VariantName,
    WriteEnum, WriteRaw, WriteStruct, WriteTuple, WriteUnion,
};

impl<W: Write, const MIN: usize, const MAX: usize> WriteRaw for ConfinedWriter<W, MIN, MAX> {
    #[inline]
    fn write_raw<const MAX_LEN: usize>(&mut self, bytes: impl AsRef<[u8]>) -> Result<(), IoError> {
        self.write_all(bytes.as_ref())
    }
}

#[derive(Debug, From)]
pub struct StrictWriter<W: WriteRaw>(W);

impl StrictWriter<ConfinedWriter<Vec<u8>, 0, 0>> {
    #[inline]
    pub fn in_memory<const MAX: usize>() -> StrictWriter<ConfinedWriter<Vec<u8>, 0, MAX>> {
        StrictWriter(ConfinedWriter::vec())
    }
}

impl StrictWriter<ConfinedWriter<WriteCounter<NullIo>, 0, 0>> {
    #[inline]
    pub fn counter<const MAX: usize>() -> StrictWriter<ConfinedWriter<WriteCounter<NullIo>, 0, MAX>>
    {
        StrictWriter(ConfinedWriter::default())
    }
}

impl StrictWriter<ConfinedWriter<NullIo, 0, 0>> {
    #[inline]
    pub fn sink<const MAX: usize>() -> StrictWriter<ConfinedWriter<NullIo, 0, MAX>> {
        StrictWriter(ConfinedWriter::sink())
    }
}

impl<W: Write> StrictWriter<ConfinedWriter<W, 0, 0>> {
    #[inline]
    pub fn stream<const MAX: usize>(writer: W) -> StrictWriter<ConfinedReaderOrWriter<W, MAX>> {
        StrictWriter(ConfinedWriter::new(writer))
    }
}

type ConfinedReaderOrWriter<W, const MAX: usize> = ConfinedWriter<W, 0, MAX>;

#[cfg(feature = "std")]
impl StrictWriter<ConfinedWriter<std::io::Stdout, 0, 0>> {
    #[inline]
    pub fn stdout<const MAX: usize>() -> StrictWriter<ConfinedWriter<std::io::Stdout, 0, MAX>> {
        StrictWriter(ConfinedWriter::new(std::io::stdout()))
    }
}

#[cfg(feature = "std")]
impl StrictWriter<ConfinedWriter<std::io::Stderr, 0, 0>> {
    #[inline]
    pub fn stderr<const MAX: usize>() -> StrictWriter<ConfinedWriter<std::io::Stderr, 0, MAX>> {
        StrictWriter(ConfinedWriter::new(std::io::stderr()))
    }
}

impl<W: WriteRaw> StrictWriter<W> {
    #[inline]
    pub fn with(writer: W) -> Self { Self(writer) }

    #[inline]
    pub fn unbox(self) -> W { self.0 }
}

impl<W: WriteRaw> TypedParent for StrictWriter<W> {}
impl<W: WriteRaw> TypedParent for UnionWriter<W> {}

impl<W: WriteRaw> TypedWrite for StrictWriter<W> {
    type TupleWriter = StructWriter<Self>;
    type StructWriter = StructWriter<Self>;
    type UnionDefiner = UnionWriter<W>;
    type RawWriter = W;

    #[inline]
    fn raw_writer(&mut self) -> &mut Self::RawWriter { &mut self.0 }

    #[inline]
    fn write_union<T: StrictUnion>(
        self,
        inner: impl FnOnce(Self::UnionDefiner) -> Result<Self, IoError>,
    ) -> Result<Self, IoError> {
        inner(UnionWriter::with::<T>(self))
    }

    #[inline]
    fn write_enum<T: StrictEnum>(self, value: T) -> Result<Self, IoError>
    where u8: From<T> {
        let tag = u8::from(value);
        #[cfg(debug_assertions)]
        debug_assert!(
            T::ALL_VARIANTS.iter().any(|(t, _)| *t == tag),
            "enum variant tag {tag} is not declared in {}",
            crate::type_name::<T>()
        );
        tag.strict_encode(self)
    }

    #[inline]
    fn write_tuple<T: StrictTuple>(
        self,
        inner: impl FnOnce(Self::TupleWriter) -> Result<Self, IoError>,
    ) -> Result<Self, IoError> {
        inner(StructWriter::tuple::<T>(self))
    }

    #[inline]
    fn write_struct<T: StrictStruct>(
        self,
        inner: impl FnOnce(Self::StructWriter) -> Result<Self, IoError>,
    ) -> Result<Self, IoError> {
        inner(StructWriter::structure::<T>(self))
    }
}

#[derive(Debug)]
pub struct StructWriter<P: TypedParent> {
    named_fields: Option<&'static [&'static str]>,
    tuple_fields: Option<u8>,
    parent: P,
    cursor: usize,
}

impl<P: TypedParent> StructWriter<P> {
    #[inline]
    pub fn structure<T: StrictStruct>(parent: P) -> Self {
        StructWriter {
            named_fields: Some(T::ALL_FIELDS),
            tuple_fields: None,
            parent,
            cursor: 0,
        }
    }

    #[inline]
    pub fn tuple<T: StrictTuple>(parent: P) -> Self {
        StructWriter {
            named_fields: None,
            tuple_fields: Some(T::FIELD_COUNT),
            parent,
            cursor: 0,
        }
    }

    #[inline]
    pub fn unnamed(parent: P, tuple: bool) -> Self {
        StructWriter {
            named_fields: None,
            tuple_fields: if tuple { Some(0) } else { None },
            parent,
            cursor: 0,
        }
    }

    #[inline]
    pub fn is_tuple(&self) -> bool { self.tuple_fields.is_some() }

    #[inline]
    pub fn is_struct(&self) -> bool { !self.is_tuple() }

    #[inline]
    pub fn fields_count(&self) -> u8 {
        self.tuple_fields.unwrap_or_else(|| {
            self.named_fields.map(|f| f.len() as u8).unwrap_or(self.cursor as u8)
        })
    }

    #[inline]
    pub fn into_parent(self) -> P { self.parent }

    #[inline]
    fn check_struct_field(&mut self, field: &FieldName) {
        debug_assert!(self.tuple_fields.is_none(), "using struct method on tuple");
        if let Some(fields) = self.named_fields {
            assert_eq!(
                fields.get(self.cursor),
                Some(&field.as_str()),
                "field '{field}' was not defined or is written out of order",
            );
        }
        self.cursor += 1;
    }

    #[inline]
    fn check_struct_complete(&self) {
        if let Some(fields) = self.named_fields {
            assert_eq!(self.cursor, fields.len(), "not all fields were written for struct");
        } else {
            assert_ne!(self.cursor, 0, "struct does not have any fields written");
        }
    }

    #[inline]
    fn check_tuple_field(&mut self) {
        if let Some(count) = self.tuple_fields {
            if count > 0 {
                assert!(
                    self.cursor < count as usize,
                    "writing more unnamed fields to tuple than declared"
                );
            }
        } else {
            panic!("writing tuple field to struct");
        }
        self.cursor += 1;
    }

    #[inline]
    fn check_tuple_complete(&self) {
        assert_ne!(self.cursor, 0, "tuple does not have any fields written");
        if let Some(count) = self.tuple_fields {
            if count > 0 {
                assert_eq!(self.cursor, count as usize, "not all fields were written for tuple");
            }
        }
    }
}

impl<P: TypedParent> DefineStruct for StructWriter<P> {
    type Parent = P;

    #[inline]
    fn define_field<T: StrictEncode>(mut self, _field: FieldName) -> Self {
        debug_assert!(self.tuple_fields.is_none(), "calling struct method on tuple");
        self.cursor += 1;
        self
    }

    #[inline]
    fn complete(self) -> P {
        assert_ne!(self.cursor, 0, "struct does not have fields defined");
        self.parent
    }
}

impl<P: TypedParent> DefineTuple for StructWriter<P> {
    type Parent = P;

    #[inline]
    fn define_field<T: StrictEncode>(mut self) -> Self {
        let count = self.tuple_fields.as_mut().expect("calling tuple method on struct");
        *count = count.checked_add(1).expect("tuple cannot contain more than 255 fields");
        self
    }

    #[inline]
    fn complete(self) -> P {
        assert_ne!(
            self.tuple_fields.expect("tuple defined as struct"),
            0,
            "tuple does not have fields defined"
        );
        self.parent
    }
}

impl<W: WriteRaw> WriteStruct for StructWriter<StrictWriter<W>> {
    type Parent = StrictWriter<W>;

    #[inline]
    fn write_field(mut self, field: FieldName, value: &impl StrictEncode) -> Result<Self, IoError> {
        self.check_struct_field(&field);
        self.parent = value.strict_encode(self.parent)?;
        Ok(self)
    }

    #[inline]
    fn complete(self) -> Self::Parent {
        self.check_struct_complete();
        self.parent
    }
}

impl<W: WriteRaw> WriteTuple for StructWriter<StrictWriter<W>> {
    type Parent = StrictWriter<W>;

    #[inline]
    fn write_field(mut self, value: &impl StrictEncode) -> Result<Self, IoError> {
        self.check_tuple_field();
        self.parent = value.strict_encode(self.parent)?;
        Ok(self)
    }

    #[inline]
    fn complete(self) -> Self::Parent {
        self.check_tuple_complete();
        self.parent
    }
}

impl<W: WriteRaw> WriteStruct for StructWriter<UnionWriter<W>> {
    type Parent = UnionWriter<W>;

    #[inline]
    fn write_field(mut self, field: FieldName, value: &impl StrictEncode) -> Result<Self, IoError> {
        self.check_struct_field(&field);
        self.parent.parent = value.strict_encode(self.parent.parent)?;
        Ok(self)
    }

    #[inline]
    fn complete(self) -> Self::Parent {
        self.check_struct_complete();
        self.parent
    }
}

impl<W: WriteRaw> WriteTuple for StructWriter<UnionWriter<W>> {
    type Parent = UnionWriter<W>;

    #[inline]
    fn write_field(mut self, value: &impl StrictEncode) -> Result<Self, IoError> {
        self.check_tuple_field();
        self.parent.parent = value.strict_encode(self.parent.parent)?;
        Ok(self)
    }

    #[inline]
    fn complete(self) -> Self::Parent {
        self.check_tuple_complete();
        self.parent
    }
}

#[derive(Debug)]
pub struct UnionWriter<W: WriteRaw> {
    variants: &'static [(u8, &'static str)],
    parent: StrictWriter<W>,
    written: bool,
    #[cfg(debug_assertions)]
    defined_count: usize,
}

impl UnionWriter<ConfinedWriter<NullIo, 0, U64MAX>> {
    #[inline]
    pub fn sink() -> Self {
        UnionWriter {
            variants: &[],
            parent: StrictWriter::sink::<U64MAX>(),
            written: false,
            #[cfg(debug_assertions)]
            defined_count: 0,
        }
    }
}

impl<W: WriteRaw> UnionWriter<W> {
    #[inline]
    pub fn with<T: StrictSum>(parent: StrictWriter<W>) -> Self {
        UnionWriter {
            variants: T::ALL_VARIANTS,
            parent,
            written: false,
            #[cfg(debug_assertions)]
            defined_count: 0,
        }
    }

    #[inline]
    pub fn is_written(&self) -> bool { self.written }

    #[inline]
    pub fn tag_by_name(&self, name: &VariantName) -> u8 {
        let target = name.as_str();
        self.variants
            .iter()
            .find(|(_, n)| *n == target)
            .map(|(tag, _)| *tag)
            .unwrap_or_else(|| panic!("unknown variant `{name}` for union or enum"))
    }

    #[inline]
    fn _define_variant(mut self, name: VariantName) -> Self {
        #[cfg(debug_assertions)]
        {
            let _ = self.tag_by_name(&name);
            self.defined_count += 1;
        }
        #[cfg(not(debug_assertions))]
        let _ = (&mut self, name);
        self
    }

    #[inline]
    fn _write_variant(mut self, name: VariantName) -> Result<Self, IoError> {
        assert!(!self.written, "multiple attempts to write variants of a union or enum");
        let tag = self.tag_by_name(&name);
        self.written = true;
        self.parent = tag.strict_encode(self.parent)?;
        Ok(self)
    }

    #[inline]
    fn _complete_definition(self) -> Self {
        #[cfg(debug_assertions)]
        {
            assert_ne!(self.defined_count, 0, "union or enum does not have any variants defined");
            assert_eq!(
                self.defined_count,
                self.variants.len(),
                "union or enum has not defined all of its declared variants"
            );
        }
        self
    }

    #[inline]
    fn _complete_write(self) -> StrictWriter<W> {
        assert!(self.written, "not a single variant is written for union or enum");
        self.parent
    }
}

impl<W: WriteRaw> DefineUnion for UnionWriter<W> {
    type Parent = StrictWriter<W>;
    type TupleDefiner = StructWriter<Self>;
    type StructDefiner = StructWriter<Self>;
    type UnionWriter = UnionWriter<W>;

    #[inline]
    fn define_unit(self, name: VariantName) -> Self { self._define_variant(name) }

    #[inline]
    fn define_tuple(
        self,
        name: VariantName,
        inner: impl FnOnce(Self::TupleDefiner) -> Self,
    ) -> Self {
        let me = self._define_variant(name);
        #[cfg(debug_assertions)]
        {
            inner(StructWriter::unnamed(me, true))
        }
        #[cfg(not(debug_assertions))]
        {
            let _ = inner;
            me
        }
    }

    #[inline]
    fn define_struct(
        self,
        name: VariantName,
        inner: impl FnOnce(Self::StructDefiner) -> Self,
    ) -> Self {
        let me = self._define_variant(name);
        #[cfg(debug_assertions)]
        {
            inner(StructWriter::unnamed(me, false))
        }
        #[cfg(not(debug_assertions))]
        {
            let _ = inner;
            me
        }
    }

    #[inline]
    fn complete(self) -> Self::UnionWriter { self._complete_definition() }
}

impl<W: WriteRaw> WriteUnion for UnionWriter<W> {
    type Parent = StrictWriter<W>;
    type TupleWriter = StructWriter<Self>;
    type StructWriter = StructWriter<Self>;

    #[inline]
    fn write_unit(self, name: VariantName) -> Result<Self, IoError> { self._write_variant(name) }

    #[inline]
    fn write_tuple(
        mut self,
        name: VariantName,
        inner: impl FnOnce(Self::TupleWriter) -> Result<Self, IoError>,
    ) -> Result<Self, IoError> {
        self = self._write_variant(name)?;
        inner(StructWriter::unnamed(self, true))
    }

    #[inline]
    fn write_struct(
        mut self,
        name: VariantName,
        inner: impl FnOnce(Self::StructWriter) -> Result<Self, IoError>,
    ) -> Result<Self, IoError> {
        self = self._write_variant(name)?;
        inner(StructWriter::unnamed(self, false))
    }

    #[inline]
    fn complete(self) -> Self::Parent { self._complete_write() }
}

impl<W: WriteRaw> DefineEnum for UnionWriter<W> {
    type Parent = StrictWriter<W>;
    type EnumWriter = UnionWriter<W>;

    #[inline]
    fn define_variant(self, name: VariantName) -> Self { self._define_variant(name) }

    #[inline]
    fn complete(self) -> Self::EnumWriter { self._complete_definition() }
}

impl<W: WriteRaw> WriteEnum for UnionWriter<W> {
    type Parent = StrictWriter<W>;

    #[inline]
    fn write_variant(self, name: VariantName) -> Result<Self, IoError> { self._write_variant(name) }

    #[inline]
    fn complete(self) -> Self::Parent { self._complete_write() }
}
