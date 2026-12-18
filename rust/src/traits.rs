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

#[cfg(feature = "alloc")]
use alloc::vec::Vec;
#[cfg(feature = "alloc")]
use core::fmt::Debug;
#[cfg(feature = "alloc")]
use core::hash::Hash;
use core::marker::PhantomData;
#[cfg(feature = "alloc")]
use core::mem::size_of;
#[cfg(feature = "alloc")]
use core::ops::Deref;

#[cfg(feature = "alloc")]
use amplify::confined::Confined;
use amplify::confined::{self, U24MAX};
use amplify::num::u24;
use amplify_io::traits::{Read as IoRead, Write as IoWrite};
#[cfg(feature = "std")]
use amplify_io::StdIo;
use amplify_io::{Cursor, ErrorKind, IoError};
use confined_io::{ConfinedIoError, ConfinedReader, ConfinedWriter};

use crate::{
    DecodeError, DecodeRawLe, DeserializeError, SerializeError, StrictReader, StrictWriter,
};

const U8_MAX: u64 = u8::MAX as u64;
const U16_MIN: u64 = U8_MAX + 1;
const U16_MAX: u64 = u16::MAX as u64;
const U24_MIN: u64 = U16_MAX + 1;
const U24_MAX: u64 = U24MAX as u64;
const U32_MIN: u64 = U24_MAX + 1;
const U32_MAX: u64 = u32::MAX as u64;
#[cfg(feature = "alloc")]
pub(crate) const MAX_PREALLOC_BYTES: usize = 64 * 1024;

#[inline]
const fn len_prefix_bytes<const MAX_LEN: usize>() -> usize {
    match MAX_LEN as u64 {
        0..=U8_MAX => 1,
        U16_MIN..=U16_MAX => 2,
        U24_MIN..=U24_MAX => 3,
        U32_MIN..=U32_MAX => 4,
        _ => 8,
    }
}

/// Low-level confined byte sink used by [`StrictEncode`].
pub trait WriteRaw {
    /// Writes a byte slice bounded by `MAX_LEN` into the underlying sink.
    fn write_raw<const MAX_LEN: usize>(&mut self, bytes: impl AsRef<[u8]>) -> Result<(), IoError>;

    /// Writes a fixed-size `LEN`-byte array into the underlying sink.
    #[inline]
    fn write_raw_array<const LEN: usize>(&mut self, raw: [u8; LEN]) -> Result<(), IoError> {
        self.write_raw::<LEN>(raw)
    }

    /// Writes a little-endian collection length prefix sized according to `MAX_LEN` (`u8`, `u16`,
    /// `u24`, `u32`, or `u64`).
    ///
    /// Returns [`ConfinedIoError::Oversize`] (wrapped in [`IoError`]) if `len > MAX_LEN`.
    ///
    /// # Portability
    ///
    /// Portable wire schemas must specify fixed-width bounds (such as `u8::MAX as usize`,
    /// `u16::MAX as usize`, `U24MAX`, or `u32::MAX as usize`) rather than architecture-dependent
    /// `usize::MAX` or `isize::MAX`, which select different prefix widths on 32-bit vs. 64-bit
    /// targets.
    #[inline]
    fn write_raw_len<const MAX_LEN: usize>(&mut self, len: usize) -> Result<(), IoError> {
        const {
            assert!(
                (MAX_LEN as u128) <= (u64::MAX as u128),
                "confined collections larger than u64::MAX must not exist"
            );
        }
        if len > MAX_LEN {
            return Err(ConfinedIoError::Oversize {
                count: len,
                max: MAX_LEN,
            }
            .into());
        }
        match MAX_LEN as u64 {
            0..=U8_MAX => self.write_raw_array((len as u8).to_le_bytes()),
            U16_MIN..=U16_MAX => self.write_raw_array((len as u16).to_le_bytes()),
            U24_MIN..=U24_MAX => self.write_raw_array(u24::with(len as u32).to_le_bytes()),
            U32_MIN..=U32_MAX => self.write_raw_array((len as u32).to_le_bytes()),
            _ => self.write_raw_array((len as u64).to_le_bytes()),
        }
    }
}

impl<T: WriteRaw + ?Sized> WriteRaw for &mut T {
    #[inline]
    fn write_raw<const MAX_LEN: usize>(&mut self, bytes: impl AsRef<[u8]>) -> Result<(), IoError> {
        (*self).write_raw::<MAX_LEN>(bytes)
    }

    #[inline]
    fn write_raw_array<const LEN: usize>(&mut self, raw: [u8; LEN]) -> Result<(), IoError> {
        (*self).write_raw_array::<LEN>(raw)
    }

    #[inline]
    fn write_raw_len<const MAX_LEN: usize>(&mut self, len: usize) -> Result<(), IoError> {
        (*self).write_raw_len::<MAX_LEN>(len)
    }
}

/// Low-level confined byte source used by [`StrictDecode`].
pub trait ReadRaw {
    /// Fills `buf` with exact bytes (bounded by `MAX_LEN`) from the underlying source.
    fn read_raw_buf<const MAX_LEN: usize>(&mut self, buf: &mut [u8]) -> Result<(), IoError>;

    /// Reads a fixed-size `LEN`-byte array from the underlying source.
    #[inline]
    fn read_raw_array<const LEN: usize>(&mut self) -> Result<[u8; LEN], IoError> {
        let mut buf = [0u8; LEN];
        self.read_raw_buf::<LEN>(&mut buf)?;
        Ok(buf)
    }

    /// Reads exactly `len` bytes (bounded by `MAX_LEN`) from the underlying source.
    #[cfg(feature = "alloc")]
    fn read_raw<const MAX_LEN: usize>(&mut self, len: usize) -> Result<Vec<u8>, IoError> {
        if len > MAX_LEN {
            return Err(ConfinedIoError::Oversize {
                count: len,
                max: MAX_LEN,
            }
            .into());
        }
        if len <= MAX_PREALLOC_BYTES {
            let mut buf = Vec::new();
            buf.try_reserve_exact(len).map_err(|_| IoError::from_kind(ErrorKind::OutOfMemory))?;
            buf.resize(len, 0);
            self.read_raw_buf::<MAX_LEN>(&mut buf)?;
            return Ok(buf);
        }
        let mut buf = Vec::new();
        let mut remaining = len;
        while remaining > 0 {
            let chunk = remaining.min(MAX_PREALLOC_BYTES);
            buf.try_reserve(chunk).map_err(|_| IoError::from_kind(ErrorKind::OutOfMemory))?;
            let start = buf.len();
            buf.resize(start + chunk, 0);
            self.read_raw_buf::<MAX_LEN>(&mut buf[start..])?;
            remaining -= chunk;
        }
        Ok(buf)
    }

    /// Reads a little-endian collection length prefix sized according to `MAX_LEN` (`u8`, `u16`,
    /// `u24`, `u32`, or `u64`) and validates `len <= MAX_LEN`.
    ///
    /// # Portability
    ///
    /// Portable wire schemas must specify fixed-width bounds (such as `u8::MAX as usize`,
    /// `u16::MAX as usize`, `U24MAX`, or `u32::MAX as usize`) rather than architecture-dependent
    /// `usize::MAX` or `isize::MAX`, which select different prefix widths on 32-bit vs. 64-bit
    /// targets.
    #[inline]
    fn read_raw_len<const MAX_LEN: usize>(&mut self) -> Result<usize, DecodeError> {
        const {
            assert!(
                (MAX_LEN as u128) <= (u64::MAX as u128),
                "confined collections larger than u64::MAX must not exist"
            );
        }
        let raw_len: u64 = match MAX_LEN as u64 {
            0..=U8_MAX => u64::from(u8::decode_raw_le(self)?),
            U16_MIN..=U16_MAX => u64::from(u16::decode_raw_le(self)?),
            U24_MIN..=U24_MAX => u64::from(u24::decode_raw_le(self)?.to_u32()),
            U32_MIN..=U32_MAX => u64::from(u32::decode_raw_le(self)?),
            _ => u64::decode_raw_le(self)?,
        };
        let len = usize::try_from(raw_len).map_err(|_| {
            DecodeError::from(confined::Error::Oversize {
                len: usize::MAX,
                max_len: MAX_LEN,
            })
        })?;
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

impl<T: ReadRaw + ?Sized> ReadRaw for &mut T {
    #[inline]
    fn read_raw_buf<const MAX_LEN: usize>(&mut self, buf: &mut [u8]) -> Result<(), IoError> {
        (*self).read_raw_buf::<MAX_LEN>(buf)
    }

    #[inline]
    fn read_raw_array<const LEN: usize>(&mut self) -> Result<[u8; LEN], IoError> {
        (*self).read_raw_array::<LEN>()
    }

    #[cfg(feature = "alloc")]
    #[inline]
    fn read_raw<const MAX_LEN: usize>(&mut self, len: usize) -> Result<Vec<u8>, IoError> {
        (*self).read_raw::<MAX_LEN>(len)
    }

    #[inline]
    fn read_raw_len<const MAX_LEN: usize>(&mut self) -> Result<usize, DecodeError> {
        (*self).read_raw_len::<MAX_LEN>()
    }
}

struct CountingWriter<W: WriteRaw> {
    inner: W,
    bytes_written: usize,
}

impl<W: WriteRaw> WriteRaw for CountingWriter<W> {
    #[inline]
    fn write_raw<const MAX_LEN: usize>(&mut self, bytes: impl AsRef<[u8]>) -> Result<(), IoError> {
        let slice = bytes.as_ref();
        self.inner.write_raw::<MAX_LEN>(slice)?;
        self.bytes_written = self.bytes_written.saturating_add(slice.len());
        Ok(())
    }

    #[inline]
    fn write_raw_array<const LEN: usize>(&mut self, raw: [u8; LEN]) -> Result<(), IoError> {
        self.inner.write_raw_array::<LEN>(raw)?;
        self.bytes_written = self.bytes_written.saturating_add(LEN);
        Ok(())
    }

    #[inline]
    fn write_raw_len<const MAX_LEN: usize>(&mut self, len: usize) -> Result<(), IoError> {
        self.inner.write_raw_len::<MAX_LEN>(len)?;
        self.bytes_written = self.bytes_written.saturating_add(len_prefix_bytes::<MAX_LEN>());
        Ok(())
    }
}

pub(crate) struct CountingReader<'a, R: ReadRaw + ?Sized> {
    pub(crate) inner: &'a mut R,
    pub(crate) bytes_read: usize,
}

impl<R: ReadRaw + ?Sized> ReadRaw for CountingReader<'_, R> {
    #[inline]
    fn read_raw_buf<const MAX_LEN: usize>(&mut self, buf: &mut [u8]) -> Result<(), IoError> {
        self.inner.read_raw_buf::<MAX_LEN>(buf)?;
        self.bytes_read = self.bytes_read.saturating_add(buf.len());
        Ok(())
    }

    #[inline]
    fn read_raw_array<const LEN: usize>(&mut self) -> Result<[u8; LEN], IoError> {
        let arr = self.inner.read_raw_array::<LEN>()?;
        self.bytes_read = self.bytes_read.saturating_add(LEN);
        Ok(arr)
    }

    #[cfg(feature = "alloc")]
    #[inline]
    fn read_raw<const MAX_LEN: usize>(&mut self, len: usize) -> Result<Vec<u8>, IoError> {
        let buf = self.inner.read_raw::<MAX_LEN>(len)?;
        self.bytes_read = self.bytes_read.saturating_add(buf.len());
        Ok(buf)
    }

    #[inline]
    fn read_raw_len<const MAX_LEN: usize>(&mut self) -> Result<usize, DecodeError> {
        let len = self.inner.read_raw_len::<MAX_LEN>()?;
        self.bytes_read = self.bytes_read.saturating_add(len_prefix_bytes::<MAX_LEN>());
        Ok(len)
    }
}

/// Deterministic binary encoding of a value into a [`WriteRaw`] sink.
///
/// # Key Ordering Invariant
///
/// When encoding `BTreeSet<T>` or `BTreeMap<K, V>`, `Ord`/`Eq` implementations on `T` and `K`
/// **must not** inspect transient fields marked with `#[strict_type(skip)]` /
/// `#[strict_encoding(skip)]`. Skipped fields are initialized to `Default::default()` upon
/// decoding, which would alter key ordering or uniqueness and cause canonical roundtrip decoding
/// to fail with [`DecodeError::BrokenSetOrder`], [`DecodeError::BrokenMapOrder`],
/// [`DecodeError::RepeatedSetValue`], or [`DecodeError::RepeatedMapValue`].
pub trait StrictEncode {
    /// Encodes `self` into `writer` and returns the updated writer.
    fn strict_encode<W: WriteRaw>(&self, writer: W) -> Result<W, IoError>;

    /// Convenience helper that encodes `self` into `writer` without returning the wrapped writer.
    #[inline]
    fn strict_write(&self, writer: impl WriteRaw) -> Result<(), IoError> {
        self.strict_encode(StrictWriter::with(writer)).map(|_| ())
    }

    #[doc(hidden)]
    #[inline]
    fn strict_encode_slice<W: WriteRaw, const MAX_LEN: usize>(
        slice: &[Self],
        writer: W,
    ) -> Result<W, IoError>
    where
        Self: Sized,
    {
        if slice.len() > MAX_LEN {
            return Err(ConfinedIoError::Oversize {
                count: slice.len(),
                max: MAX_LEN,
            }
            .into());
        }
        let mut counting = CountingWriter {
            inner: writer,
            bytes_written: 0,
        };
        for item in slice {
            let before = counting.bytes_written;
            counting = item.strict_encode(counting)?;
            if counting.bytes_written == before {
                return Err(IoError::from_kind(ErrorKind::InvalidInput));
            }
        }
        Ok(counting.inner)
    }
}

/// Deterministic binary decoding of a value from a [`ReadRaw`] source.
///
/// # Memory & Ordering Considerations
///
/// - **Sum-type / skipped-field memory amplification**: For enums with skewed variant sizes (e.g.,
///   a 1-byte unit variant alongside a multi-kilobyte payload variant) or structs with large
///   `#[strict_type(skip)]` fields, each 1-byte element on the wire occupies `size_of::<Self>()`
///   bytes in `Vec<Self>`. Box disproportionately large enum variants (`Box<LargePayload>`) and
///   choose tight `MAX_LEN` collection bounds accordingly.
/// - **Set and map keys**: `Ord`/`Eq` on `BTreeSet` elements and `BTreeMap` keys **must not**
///   depend on `#[strict_type(skip)]` fields.
pub trait StrictDecode: Sized {
    /// Decodes a value of type `Self` from `reader`.
    fn strict_decode(reader: &mut impl ReadRaw) -> Result<Self, DecodeError>;

    /// Convenience helper that decodes `Self` from an owned `reader`.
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
        #[cfg(feature = "alloc")]
        {
            let vec = Self::strict_decode_vec::<LEN>(reader, LEN)?;
            Ok(<[Self; LEN]>::try_from(vec).unwrap_or_else(|_| unreachable!()))
        }
        #[cfg(not(feature = "alloc"))]
        {
            let mut slots: [Option<Self>; LEN] = [const { None }; LEN];
            let mut counting = CountingReader {
                inner: reader,
                bytes_read: 0,
            };
            for slot in &mut slots {
                let before = counting.bytes_read;
                let item = Self::strict_decode(&mut counting)?;
                if counting.bytes_read == before {
                    return Err(DecodeError::DataIntegrityError(
                        "zero-sized wire element is not allowed in variable-length collections",
                    ));
                }
                *slot = Some(item);
            }
            Ok(slots.map(|slot| slot.unwrap_or_else(|| unreachable!())))
        }
    }

    #[cfg(feature = "alloc")]
    #[doc(hidden)]
    #[inline]
    fn strict_decode_vec<const MAX_LEN: usize>(
        reader: &mut impl ReadRaw,
        len: usize,
    ) -> Result<Vec<Self>, DecodeError> {
        if len > MAX_LEN {
            return Err(confined::Error::Oversize {
                len,
                max_len: MAX_LEN,
            }
            .into());
        }
        let elem_size = size_of::<Self>();
        let mut col = Vec::new();
        let mut counting = CountingReader {
            inner: reader,
            bytes_read: 0,
        };
        for i in 0..len {
            if elem_size > 0 && elem_size <= MAX_PREALLOC_BYTES && col.len() == col.capacity() {
                let chunk = (len - i).min(MAX_PREALLOC_BYTES / elem_size);
                col.try_reserve(chunk)
                    .map_err(|_| DecodeError::from(IoError::from_kind(ErrorKind::OutOfMemory)))?;
            }
            let before = counting.bytes_read;
            let item = Self::strict_decode(&mut counting)?;
            if counting.bytes_read == before {
                return Err(DecodeError::DataIntegrityError(
                    "zero-sized wire element is not allowed in variable-length collections",
                ));
            }
            if elem_size > MAX_PREALLOC_BYTES && col.len() == col.capacity() {
                col.try_reserve(1)
                    .map_err(|_| DecodeError::from(IoError::from_kind(ErrorKind::OutOfMemory)))?;
            }
            col.push(item);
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

mod sealed {
    pub trait Sealed {}
}

#[cfg(not(feature = "alloc"))]
#[inline]
fn map_serialize_io_err<const MAX: usize>(err: IoError) -> SerializeError {
    if err == IoError::from(ConfinedIoError::Oversize { count: 1, max: 0 }) {
        return SerializeError::Confinement(confined::Error::Oversize {
            len: MAX.saturating_add(1),
            max_len: MAX,
        });
    }
    SerializeError::from(err)
}

#[cfg(feature = "alloc")]
#[inline]
fn map_serialize_io_err<const MAX: usize>(err: IoError) -> SerializeError {
    SerializeError::from(err)
}

#[cfg(not(feature = "alloc"))]
#[inline]
fn map_decode_max_err<const MAX: usize>(err: DecodeError) -> DecodeError {
    match err {
        DecodeError::Confinement(confined::Error::Oversize { len, max_len: 0 }) => {
            DecodeError::Confinement(confined::Error::Oversize {
                len: len.max(MAX.saturating_add(1)),
                max_len: MAX,
            })
        }
        other => other,
    }
}

#[cfg(feature = "alloc")]
#[inline]
fn map_decode_max_err<const MAX: usize>(err: DecodeError) -> DecodeError { err }

/// Type-level maximum byte-length marker (`0..=MAX`) used as [`StrictSerialize::MaxLen`].
#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Default)]
pub struct MaxLen<const MAX: usize>;

impl<const MAX: usize> sealed::Sealed for MaxLen<MAX> {}

impl<const MAX: usize> MaxLen<MAX> {
    /// Maximum serialized byte length represented by this marker.
    pub const MAX: usize = MAX;
}

/// Sealed trait implemented exclusively by [`MaxLen`] to bind a compile-time `MAX` byte bound to
/// buffers and confined streams for [`StrictSerialize`] and [`StrictDeserialize`].
pub trait StrictMaxLen: sealed::Sealed {
    /// Maximum serialized byte length.
    const MAX_LEN: usize;

    /// Confined in-memory byte vector bounded to `0..=Self::MAX_LEN` bytes
    /// (`Confined<Vec<u8>, 0, MAX>`).
    #[cfg(feature = "alloc")]
    type ConfinedBytes: AsRef<[u8]>
        + Deref<Target = Vec<u8>>
        + Clone
        + Eq
        + PartialEq
        + Ord
        + PartialOrd
        + Hash
        + Debug
        + Default;

    #[doc(hidden)]
    fn serialized_len<T: StrictEncode + ?Sized>(val: &T) -> Result<usize, SerializeError>;

    #[doc(hidden)]
    fn serialize_to_slice<T: StrictEncode + ?Sized>(
        val: &T,
        buf: &mut [u8],
    ) -> Result<usize, SerializeError>;

    #[doc(hidden)]
    fn serialize_io<T: StrictEncode + ?Sized>(
        val: &T,
        write: impl IoWrite,
    ) -> Result<usize, SerializeError>;

    #[cfg(feature = "alloc")]
    #[doc(hidden)]
    fn to_serialized<T: StrictEncode + ?Sized>(
        val: &T,
    ) -> Result<Self::ConfinedBytes, SerializeError>;

    #[cfg(feature = "std")]
    #[doc(hidden)]
    fn serialize_stream<T: StrictEncode + ?Sized>(
        val: &T,
        write: impl std::io::Write,
    ) -> Result<(), SerializeError>;

    #[doc(hidden)]
    fn from_serialized_slice<T: StrictDecode>(data: &[u8]) -> Result<T, DeserializeError>;

    #[doc(hidden)]
    fn deserialize_io<T: StrictDecode>(read: impl IoRead) -> Result<T, DeserializeError>;

    #[cfg(feature = "alloc")]
    #[doc(hidden)]
    fn from_serialized<T: StrictDecode>(data: Self::ConfinedBytes) -> Result<T, DeserializeError>;

    #[cfg(feature = "std")]
    #[doc(hidden)]
    fn deserialize_stream<T: StrictDecode>(read: impl std::io::Read)
        -> Result<T, DeserializeError>;
}

impl<const MAX: usize> StrictMaxLen for MaxLen<MAX> {
    const MAX_LEN: usize = MAX;
    #[cfg(feature = "alloc")]
    type ConfinedBytes = Confined<Vec<u8>, 0, MAX>;

    #[inline]
    fn serialized_len<T: StrictEncode + ?Sized>(val: &T) -> Result<usize, SerializeError> {
        const {
            assert!(
                (MAX as u128) <= (u64::MAX as u128),
                "confined serialization larger than u64::MAX must not exist"
            );
        }
        let counter = StrictWriter::counter::<MAX>();
        let writer = val.strict_encode(counter).map_err(map_serialize_io_err::<MAX>)?;
        Ok(writer.unbox().count())
    }

    #[inline]
    fn serialize_to_slice<T: StrictEncode + ?Sized>(
        val: &T,
        buf: &mut [u8],
    ) -> Result<usize, SerializeError> {
        Self::serialize_io(val, Cursor::new(buf))
    }

    #[inline]
    fn serialize_io<T: StrictEncode + ?Sized>(
        val: &T,
        write: impl IoWrite,
    ) -> Result<usize, SerializeError> {
        const {
            assert!(
                (MAX as u128) <= (u64::MAX as u128),
                "confined serialization larger than u64::MAX must not exist"
            );
        }
        let writer = ConfinedWriter::<_, 0, MAX>::new(write);
        let writer = val.strict_encode(writer).map_err(map_serialize_io_err::<MAX>)?;
        Ok(writer.count())
    }

    #[cfg(feature = "alloc")]
    #[inline]
    fn to_serialized<T: StrictEncode + ?Sized>(
        val: &T,
    ) -> Result<Confined<Vec<u8>, 0, MAX>, SerializeError> {
        const {
            assert!(
                (MAX as u128) <= (u64::MAX as u128),
                "confined serialization larger than u64::MAX must not exist"
            );
        }
        let ast_data = StrictWriter::in_memory::<MAX>();
        Ok(val.strict_encode(ast_data)?.unbox().into_confined()?)
    }

    #[cfg(feature = "std")]
    #[inline]
    fn serialize_stream<T: StrictEncode + ?Sized>(
        val: &T,
        write: impl std::io::Write,
    ) -> Result<(), SerializeError> {
        Self::serialize_io(val, StdIo::new(write)).map(|_| ())
    }

    #[inline]
    fn from_serialized_slice<T: StrictDecode>(data: &[u8]) -> Result<T, DeserializeError> {
        const {
            assert!(
                (MAX as u128) <= (u64::MAX as u128),
                "confined serialization larger than u64::MAX must not exist"
            );
        }
        if data.len() > MAX {
            return Err(DecodeError::Confinement(confined::Error::Oversize {
                len: data.len(),
                max_len: MAX,
            })
            .into());
        }
        let mut reader = StrictReader::in_memory::<MAX>(data);
        let me = T::strict_decode(&mut reader).map_err(map_decode_max_err::<MAX>)?;
        let cursor = reader.into_cursor();
        if !cursor.is_eof() {
            return Err(DeserializeError::DataNotEntirelyConsumed);
        }
        Ok(me)
    }

    #[inline]
    fn deserialize_io<T: StrictDecode>(mut read: impl IoRead) -> Result<T, DeserializeError> {
        const {
            assert!(
                (MAX as u128) <= (u64::MAX as u128),
                "confined serialization larger than u64::MAX must not exist"
            );
        }
        let reader = ConfinedReader::<_, 0, MAX>::new(&mut read);
        let me = T::strict_read(reader).map_err(map_decode_max_err::<MAX>)?;
        match read.read_exact(&mut [0u8; 1]) {
            Err(err) if err.kind() == ErrorKind::UnexpectedEof => Ok(me),
            Err(err) => Err(err.into()),
            Ok(()) => Err(DeserializeError::DataNotEntirelyConsumed),
        }
    }

    #[cfg(feature = "alloc")]
    #[inline]
    fn from_serialized<T: StrictDecode>(
        ast_data: Confined<Vec<u8>, 0, MAX>,
    ) -> Result<T, DeserializeError> {
        Self::from_serialized_slice(ast_data.as_slice())
    }

    #[cfg(feature = "std")]
    #[inline]
    fn deserialize_stream<T: StrictDecode>(
        read: impl std::io::Read,
    ) -> Result<T, DeserializeError> {
        Self::deserialize_io(StdIo::new(read))
    }
}

/// Type alias for the confined byte buffer produced by [`StrictSerialize::to_strict_serialized`]
/// and accepted by [`StrictDeserialize::from_strict_serialized`].
#[cfg(feature = "alloc")]
pub type SerializedBytes<T> = <<T as StrictSerialize>::MaxLen as StrictMaxLen>::ConfinedBytes;

/// Whole-object confined serialization into byte buffers or streams bounded by [`Self::MaxLen`].
///
/// ```
/// use strict_encoding::{
///     DecodeError, IoError, MaxLen, ReadRaw, StrictDecode, StrictDeserialize, StrictEncode,
///     StrictSerialize, WriteRaw,
/// };
///
/// #[derive(Clone, PartialEq, Eq, Debug)]
/// struct Header(u16, u8);
///
/// impl StrictEncode for Header {
///     fn strict_encode<W: WriteRaw>(&self, writer: W) -> Result<W, IoError> {
///         let writer = self.0.strict_encode(writer)?;
///         self.1.strict_encode(writer)
///     }
/// }
/// impl StrictDecode for Header {
///     fn strict_decode(reader: &mut impl ReadRaw) -> Result<Self, DecodeError> {
///         Ok(Self(u16::strict_decode(reader)?, u8::strict_decode(reader)?))
///     }
/// }
/// impl StrictSerialize for Header {
///     type MaxLen = MaxLen<16>;
/// }
/// impl StrictDeserialize for Header {}
///
/// let hdr = Header(0x0102, 0x7F);
/// let mut buf = [0u8; 16];
/// let n = hdr.strict_serialize_to_slice(&mut buf).unwrap();
/// assert_eq!(Header::from_strict_serialized_slice(&buf[..n]).unwrap(), hdr);
/// # #[cfg(feature = "alloc")]
/// # {
/// let raw = hdr.to_strict_serialized().unwrap();
/// assert_eq!(Header::from_strict_serialized(raw).unwrap(), hdr);
/// # }
/// ```
pub trait StrictSerialize: StrictEncode {
    /// Maximum serialized byte length marker ([`MaxLen`]).
    type MaxLen: StrictMaxLen;

    /// Computes the exact strict-serialized byte length of `self`, failing if it exceeds
    /// [`Self::MaxLen`].
    #[inline]
    fn strict_serialized_len(&self) -> Result<usize, SerializeError> {
        <Self::MaxLen as StrictMaxLen>::serialized_len(self)
    }

    /// Serializes `self` into `buf`, enforcing [`Self::MaxLen`] and returning the number of bytes
    /// written.
    #[inline]
    fn strict_serialize_to_slice(&self, buf: &mut [u8]) -> Result<usize, SerializeError> {
        <Self::MaxLen as StrictMaxLen>::serialize_to_slice(self, buf)
    }

    /// Serializes `self` into an [`amplify_io::traits::Write`] stream, enforcing [`Self::MaxLen`]
    /// and returning the number of bytes written.
    #[inline]
    fn strict_serialize_io(&self, write: impl IoWrite) -> Result<usize, SerializeError> {
        <Self::MaxLen as StrictMaxLen>::serialize_io(self, write)
    }

    /// Serializes `self` into an in-memory [`Confined`] byte vector bounded by [`Self::MaxLen`].
    #[cfg(feature = "alloc")]
    #[inline]
    fn to_strict_serialized(
        &self,
    ) -> Result<<Self::MaxLen as StrictMaxLen>::ConfinedBytes, SerializeError> {
        <Self::MaxLen as StrictMaxLen>::to_serialized(self)
    }

    /// Serializes `self` into a standard [`std::io::Write`] stream, enforcing [`Self::MaxLen`].
    #[cfg(feature = "std")]
    #[inline]
    fn strict_serialize(&self, write: impl std::io::Write) -> Result<(), SerializeError> {
        <Self::MaxLen as StrictMaxLen>::serialize_stream(self, write)
    }
}

/// Whole-object confined deserialization from byte buffers or streams bounded by
/// [`StrictSerialize::MaxLen`].
///
/// Because [`StrictSerialize`] is a supertrait of `StrictDeserialize`, deserialization always uses
/// the exact same [`StrictSerialize::MaxLen`] bound as serialization:
///
/// ```compile_fail
/// use strict_encoding::{DecodeError, ReadRaw, StrictDecode, StrictDeserialize};
///
/// struct MissingSerialize(u8);
///
/// impl StrictDecode for MissingSerialize {
///     fn strict_decode(reader: &mut impl ReadRaw) -> Result<Self, DecodeError> {
///         u8::strict_decode(reader).map(Self)
///     }
/// }
///
/// // Fails to compile because `StrictSerialize` (and its `MaxLen`) is not implemented.
/// impl StrictDeserialize for MissingSerialize {}
/// ```
pub trait StrictDeserialize: StrictSerialize + StrictDecode {
    /// Deserializes `Self` from a byte slice bounded by [`StrictSerialize::MaxLen`], rejecting
    /// trailing bytes with [`DeserializeError::DataNotEntirelyConsumed`].
    #[inline]
    fn from_strict_serialized_slice(data: &[u8]) -> Result<Self, DeserializeError> {
        <Self::MaxLen as StrictMaxLen>::from_serialized_slice(data)
    }

    /// Deserializes `Self` from an [`amplify_io::traits::Read`] stream within
    /// [`StrictSerialize::MaxLen`] bytes, verifying the stream reaches EOF immediately afterward.
    #[inline]
    fn strict_deserialize_io(read: impl IoRead) -> Result<Self, DeserializeError> {
        <Self::MaxLen as StrictMaxLen>::deserialize_io(read)
    }

    /// Deserializes `Self` from an in-memory [`Confined`] byte vector bounded by
    /// [`StrictSerialize::MaxLen`], rejecting trailing bytes with
    /// [`DeserializeError::DataNotEntirelyConsumed`].
    #[cfg(feature = "alloc")]
    #[inline]
    fn from_strict_serialized(
        ast_data: <Self::MaxLen as StrictMaxLen>::ConfinedBytes,
    ) -> Result<Self, DeserializeError> {
        <Self::MaxLen as StrictMaxLen>::from_serialized(ast_data)
    }

    /// Deserializes `Self` from a [`std::io::Read`] stream within [`StrictSerialize::MaxLen`]
    /// bytes, verifying the stream reaches EOF immediately afterward.
    #[cfg(feature = "std")]
    #[inline]
    fn strict_deserialize(read: impl std::io::Read) -> Result<Self, DeserializeError> {
        <Self::MaxLen as StrictMaxLen>::deserialize_stream(read)
    }
}
