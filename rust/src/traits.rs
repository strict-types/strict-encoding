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
use amplify_io::{ErrorKind, IoError};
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
/// Maximum stack buffer byte size (`4 KiB`) used when decoding fixed-size `[T; LEN]` arrays before
/// falling back to heap-backed decoding (when the `alloc` feature is enabled).
#[cfg(feature = "alloc")]
pub(crate) const STACK_ARRAY_LIMIT: usize = 4096;
/// Stack probe size (`1 KiB`) read before reserving heap memory when decoding raw byte buffers
/// larger than [`STACK_ARRAY_LIMIT`].
#[cfg(feature = "alloc")]
const INITIAL_PROBE_BYTES: usize = 1024;
/// Maximum byte capacity (`64 KiB`) reserved in a single step when decoding variable-length
/// collections or raw byte buffers from untrusted length prefixes.
#[cfg(feature = "alloc")]
pub(crate) const MAX_PREALLOC_BYTES: usize = 64 * 1024;

/// Computes the wire byte width (`1`, `2`, `3`, `4`, or `8`) of the little-endian length prefix
/// used for collections confined to at most `MAX_LEN` elements or bytes.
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

/// Allocates a `Vec<u8>` of `len` bytes in bounded chunks of at most [`MAX_PREALLOC_BYTES`] and
/// populates each chunk using `read_chunk`.
///
/// Rejects `len > isize::MAX as usize` upfront, and for buffers larger than [`STACK_ARRAY_LIMIT`]
/// reads an initial `1 KiB` stack probe before touching the heap allocator so hostile
/// multi-megabyte or multi-gigabyte length prefixes on truncated streams fail with zero heap
/// allocations.
#[cfg(feature = "alloc")]
#[inline]
pub(crate) fn alloc_and_read_vec(
    len: usize,
    mut read_chunk: impl FnMut(&mut [u8]) -> Result<(), IoError>,
) -> Result<Vec<u8>, IoError> {
    if len > isize::MAX as usize {
        return Err(IoError::from_kind(ErrorKind::OutOfMemory));
    }
    if len == 0 {
        return Ok(Vec::new());
    }
    if len <= STACK_ARRAY_LIMIT {
        let mut buf = Vec::new();
        buf.try_reserve_exact(len).map_err(|_| IoError::from_kind(ErrorKind::OutOfMemory))?;
        buf.resize(len, 0);
        read_chunk(&mut buf)?;
        return Ok(buf);
    }
    let mut probe = [0u8; INITIAL_PROBE_BYTES];
    read_chunk(&mut probe)?;
    if len <= MAX_PREALLOC_BYTES {
        let mut buf = Vec::new();
        buf.try_reserve_exact(len).map_err(|_| IoError::from_kind(ErrorKind::OutOfMemory))?;
        buf.resize(len, 0);
        buf[..INITIAL_PROBE_BYTES].copy_from_slice(&probe);
        read_chunk(&mut buf[INITIAL_PROBE_BYTES..])?;
        return Ok(buf);
    }
    let mut buf = Vec::new();
    buf.try_reserve(MAX_PREALLOC_BYTES).map_err(|_| IoError::from_kind(ErrorKind::OutOfMemory))?;
    buf.resize(MAX_PREALLOC_BYTES, 0);
    buf[..INITIAL_PROBE_BYTES].copy_from_slice(&probe);
    read_chunk(&mut buf[INITIAL_PROBE_BYTES..])?;
    let mut remaining = len - MAX_PREALLOC_BYTES;
    while remaining > 0 {
        let chunk = remaining.min(MAX_PREALLOC_BYTES);
        buf.try_reserve(chunk).map_err(|_| IoError::from_kind(ErrorKind::OutOfMemory))?;
        let start = buf.len();
        buf.resize(start + chunk, 0);
        read_chunk(&mut buf[start..])?;
        remaining -= chunk;
    }
    Ok(buf)
}

/// Decodes `len` elements of a type guaranteed to consume at least 1 wire byte per element into a
/// `Vec<T>`, performing lazy fallible reservations capped at [`MAX_PREALLOC_BYTES`] without
/// per-element [`CountingReader`] overhead.
#[cfg(feature = "alloc")]
#[inline]
pub(crate) fn decode_fixed_nonzero_vec<T: StrictDecode, const MAX_LEN: usize>(
    reader: &mut impl ReadRaw,
    len: usize,
) -> Result<Vec<T>, DecodeError> {
    if len > MAX_LEN {
        return Err(confined::Error::Oversize {
            len,
            max_len: MAX_LEN,
        }
        .into());
    }
    if len == 0 {
        return Ok(Vec::new());
    }
    let elem_size = size_of::<T>();
    if elem_size > 0 && len > (isize::MAX as usize) / elem_size {
        return Err(DecodeError::from(IoError::from_kind(ErrorKind::OutOfMemory)));
    }
    let mut col = Vec::new();
    for i in 0..len {
        let item = T::strict_decode(reader)?;
        if elem_size > 0 && col.len() == col.capacity() {
            let rem = len - i;
            let max_chunk = (MAX_PREALLOC_BYTES / elem_size).max(1);
            let res = if rem <= max_chunk && col.is_empty() {
                col.try_reserve_exact(rem)
            } else {
                col.try_reserve(rem.min(max_chunk))
            };
            res.map_err(|_| DecodeError::from(IoError::from_kind(ErrorKind::OutOfMemory)))?;
        }
        col.push(item);
    }
    Ok(col)
}

/// Low-level confined byte sink used by [`StrictEncode`].
pub trait WriteRaw {
    /// Writes all bytes of `bytes` into the underlying sink, rejecting `bytes.as_ref().len() >
    /// MAX_LEN` (or writes exceeding the sink's remaining stream confinement allowance) with
    /// [`ConfinedIoError::Oversize`] wrapped in [`IoError`].
    fn write_raw<const MAX_LEN: usize>(&mut self, bytes: impl AsRef<[u8]>) -> Result<(), IoError>;

    /// Writes a fixed-size `LEN`-byte array directly into the underlying sink without a length
    /// prefix, enforcing any outer stream confinement bound.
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
    /// Fills `buf` completely with exact bytes from the underlying source, rejecting `buf.len() >
    /// MAX_LEN` (or reads exceeding the source's remaining stream confinement allowance) with
    /// [`ConfinedIoError::Oversize`] wrapped in [`IoError`], and returning
    /// [`ErrorKind::UnexpectedEof`] if fewer than `buf.len()` bytes are available.
    fn read_raw_buf<const MAX_LEN: usize>(&mut self, buf: &mut [u8]) -> Result<(), IoError>;

    /// Reads an exact fixed-size `LEN`-byte array on the stack from the underlying source without
    /// reading a length prefix, enforcing any outer stream confinement bound.
    #[inline]
    fn read_raw_array<const LEN: usize>(&mut self) -> Result<[u8; LEN], IoError> {
        let mut buf = [0u8; LEN];
        self.read_raw_buf::<LEN>(&mut buf)?;
        Ok(buf)
    }

    /// Allocates and reads an exact `len`-byte vector bounded by `MAX_LEN` from the underlying
    /// source.
    ///
    /// Rejects `len > MAX_LEN` with [`ConfinedIoError::Oversize`] before allocating and reserves
    /// heap memory fallibly in chunks of at most `64 KiB` so truncated streams with large length
    /// prefixes cannot cause unbounded memory allocation.
    #[cfg(feature = "alloc")]
    fn read_raw<const MAX_LEN: usize>(&mut self, len: usize) -> Result<Vec<u8>, IoError> {
        if len > MAX_LEN {
            return Err(ConfinedIoError::Oversize {
                count: len,
                max: MAX_LEN,
            }
            .into());
        }
        alloc_and_read_vec(len, |chunk| self.read_raw_buf::<MAX_LEN>(chunk))
    }

    /// Reads a little-endian collection length prefix sized according to `MAX_LEN` (`u8`, `u16`,
    /// `u24`, `u32`, or `u64`) and validates `len <= MAX_LEN`, returning
    /// [`DecodeError::Confinement`] (`confined::Error::Oversize`) if the decoded count exceeds
    /// `MAX_LEN` or `usize::MAX`.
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

/// Internal [`WriteRaw`] wrapper tracking total wire bytes written so sequence encoders can detect
/// and reject zero-wire-byte elements.
pub(crate) struct CountingWriter<W: WriteRaw> {
    pub(crate) inner: W,
    pub(crate) bytes_written: usize,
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

/// Internal [`ReadRaw`] wrapper tracking total wire bytes read so sequence decoders can detect and
/// reject zero-wire-byte elements before spinning on large untrusted counts.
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
    /// Deterministically encodes `self` in canonical strict binary format into `writer` and
    /// returns the updated writer by value for chaining.
    fn strict_encode<W: WriteRaw>(&self, writer: W) -> Result<W, IoError>;

    /// Wraps `writer` in [`StrictWriter`] and encodes `self` into it, discarding the returned
    /// writer wrapper for convenient call-site usage.
    #[inline]
    fn strict_write(&self, writer: impl WriteRaw) -> Result<(), IoError> {
        self.strict_encode(StrictWriter::with(writer)).map(|_| ())
    }

    /// Encodes a contiguous slice of `Self` elements sequentially without writing a length prefix.
    ///
    /// Used internally to back `[T; LEN]`, `Confined<Vec<T>, ...>`, `Confined<VecDeque<T>, ...>`,
    /// and `heapless` sequence codecs while allowing `u8` and fixed-width primitives to override
    /// it with direct bulk or uncounted loops.
    ///
    /// Rejects `slice.len() > MAX_LEN` with [`ConfinedIoError::Oversize`] and rejects elements
    /// that emit zero wire bytes (such as `()` or `PhantomData`) with [`ErrorKind::InvalidInput`].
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
        if slice.is_empty() {
            return Ok(writer);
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
/// # Security, Memory & Portability Considerations
///
/// - **Sum-type / skipped-field memory amplification**: For enums with skewed variant sizes (e.g.,
///   a 1-byte unit variant alongside a multi-kilobyte payload variant) or structs with large
///   `#[strict_type(skip)]` fields, each 1-byte element on the wire occupies `size_of::<Self>()`
///   bytes in `Vec<Self>`. Box disproportionately large enum variants (`Box<LargePayload>`) and
///   choose tight `MAX_LEN` collection bounds accordingly.
/// - **Bounded nesting depth**: Strict-encoded schemas should be finite, non-recursive DAGs (as
///   enforced by `strict_types`). Unbounded recursive Rust types (e.g., via `Box<Self>` or
///   `Confined<Vec<Self>, ...>`) can exhaust call-stack frames on deeply nested adversarial inputs
///   unless recursion depth is bounded by the type's own structure.
/// - **Portable `Heapless*` bounds**: When using `amplify::confined::{HeaplessVec, HeaplessDeque,
///   HeaplessString}`, always specify explicit `MIN` and `MAX` const arguments (rather than relying
///   on the default `MAX = usize::MAX`), since `usize::MAX` selects different length-prefix widths
///   on 32-bit vs. 64-bit targets.
/// - **Set and map keys**: `Ord`/`Eq` on `BTreeSet` elements and `BTreeMap` keys **must not**
///   depend on `#[strict_type(skip)]` fields.
pub trait StrictDecode: Sized {
    /// Deterministically decodes a canonical `Self` value from `reader`, validating all tag,
    /// structural, ordering, text-encoding, and confinement invariants.
    fn strict_decode(reader: &mut impl ReadRaw) -> Result<Self, DecodeError>;

    /// Wraps an owned `reader` in [`StrictReader`] and decodes `Self` from it without requiring a
    /// mutable binding at the call site.
    #[inline]
    fn strict_read(reader: impl ReadRaw) -> Result<Self, DecodeError> {
        let mut r = StrictReader::with(reader);
        Self::strict_decode(&mut r)
    }

    /// Decodes `LEN` consecutive `Self` elements into `[Self; LEN]` without reading a length
    /// prefix.
    ///
    /// Used internally to implement `StrictDecode` for `[T; LEN]` while allowing `u8` and
    /// fixed-width primitives to override it with direct array reads. Decodes directly on the
    /// stack whenever the temporary slot array fits within `4 KiB` (or when `alloc` is disabled),
    /// falling back to chunked heap decoding via [`Self::strict_decode_vec`] for larger arrays
    /// under `alloc` to avoid stack overflow. Rejects elements that consume zero wire bytes with
    /// [`DecodeError::DataIntegrityError`].
    #[doc(hidden)]
    #[inline]
    fn strict_decode_array<const LEN: usize>(
        reader: &mut impl ReadRaw,
    ) -> Result<[Self; LEN], DecodeError> {
        #[cfg(feature = "alloc")]
        if LEN.saturating_mul(size_of::<Option<Self>>()) > STACK_ARRAY_LIMIT {
            let vec = Self::strict_decode_vec::<LEN>(reader, LEN)?;
            return Ok(<[Self; LEN]>::try_from(vec).unwrap_or_else(|_| unreachable!()));
        }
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

    /// Decodes `len` consecutive `Self` elements (following an already-decoded length prefix) into
    /// a heap-allocated `Vec<Self>` bounded by `MAX_LEN`.
    ///
    /// Rejects `len > MAX_LEN` with [`DecodeError::Confinement`] (`confined::Error::Oversize`),
    /// rejects zero-wire-byte elements with [`DecodeError::DataIntegrityError`], and reserves heap
    /// capacity lazily in chunks of at most `64 KiB` only after the first element decodes from the
    /// wire so truncated hostile inputs cannot trigger upfront allocations.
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
        if len == 0 {
            return Ok(Vec::new());
        }
        let elem_size = size_of::<Self>();
        if elem_size > 0 && len > (isize::MAX as usize) / elem_size {
            return Err(DecodeError::from(IoError::from_kind(ErrorKind::OutOfMemory)));
        }
        let mut col = Vec::new();
        let mut counting = CountingReader {
            inner: reader,
            bytes_read: 0,
        };
        for i in 0..len {
            let before = counting.bytes_read;
            let item = Self::strict_decode(&mut counting)?;
            if counting.bytes_read == before {
                return Err(DecodeError::DataIntegrityError(
                    "zero-sized wire element is not allowed in variable-length collections",
                ));
            }
            if elem_size > 0 && col.len() == col.capacity() {
                let rem = len - i;
                let max_chunk = (MAX_PREALLOC_BYTES / elem_size).max(1);
                let res = if rem <= max_chunk && col.is_empty() {
                    col.try_reserve_exact(rem)
                } else {
                    col.try_reserve(rem.min(max_chunk))
                };
                res.map_err(|_| DecodeError::from(IoError::from_kind(ErrorKind::OutOfMemory)))?;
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

/// [`WriteRaw`] adapter used by [`StrictMaxLen`] in `no_alloc` builds to preserve the exact
/// `(attempted_len, violated_max)` pair across static [`IoError`] sentinels for both outer stream
/// `MAX` bounds and inner field `MAX_LEN` checks.
#[cfg(not(feature = "alloc"))]
struct MaxLenWriter<W, const MAX: usize> {
    inner: ConfinedWriter<W, 0, MAX>,
    oversize: Option<(usize, usize)>,
}

#[cfg(not(feature = "alloc"))]
impl<W: IoWrite, const MAX: usize> WriteRaw for MaxLenWriter<W, MAX> {
    #[inline]
    fn write_raw<const MAX_LEN: usize>(&mut self, bytes: impl AsRef<[u8]>) -> Result<(), IoError> {
        let slice = bytes.as_ref();
        if slice.len() > MAX_LEN {
            self.oversize = Some((slice.len(), MAX_LEN));
            return Err(ConfinedIoError::Oversize {
                count: slice.len(),
                max: MAX_LEN,
            }
            .into());
        }
        if slice.len() > self.inner.remaining() {
            let attempted = self.inner.count().saturating_add(slice.len());
            self.oversize = Some((attempted, MAX));
            return Err(ConfinedIoError::Oversize {
                count: attempted,
                max: MAX,
            }
            .into());
        }
        self.inner.write_all(slice)
    }

    #[inline]
    fn write_raw_array<const LEN: usize>(&mut self, raw: [u8; LEN]) -> Result<(), IoError> {
        if LEN > self.inner.remaining() {
            let attempted = self.inner.count().saturating_add(LEN);
            self.oversize = Some((attempted, MAX));
            return Err(ConfinedIoError::Oversize {
                count: attempted,
                max: MAX,
            }
            .into());
        }
        self.inner.write_all(&raw)
    }

    #[inline]
    fn write_raw_len<const MAX_LEN: usize>(&mut self, len: usize) -> Result<(), IoError> {
        const {
            assert!(
                (MAX_LEN as u128) <= (u64::MAX as u128),
                "confined collections larger than u64::MAX must not exist"
            );
        }
        if len > MAX_LEN {
            self.oversize = Some((len, MAX_LEN));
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

/// [`ReadRaw`] adapter used by [`StrictMaxLen`] in `no_alloc` builds to preserve the exact
/// `(attempted_len, violated_max)` pair across static [`IoError`] sentinels without overwriting
/// genuine inner `read_raw_len::<0>()` confinement errors.
#[cfg(not(feature = "alloc"))]
struct MaxLenReader<R, const MAX: usize> {
    inner: ConfinedReader<R, 0, MAX>,
    oversize: Option<(usize, usize)>,
}

#[cfg(not(feature = "alloc"))]
impl<R: IoRead, const MAX: usize> ReadRaw for MaxLenReader<R, MAX> {
    #[inline]
    fn read_raw_buf<const MAX_LEN: usize>(&mut self, buf: &mut [u8]) -> Result<(), IoError> {
        if buf.len() > MAX_LEN {
            self.oversize = Some((buf.len(), MAX_LEN));
            return Err(ConfinedIoError::Oversize {
                count: buf.len(),
                max: MAX_LEN,
            }
            .into());
        }
        if buf.len() > self.inner.remaining() {
            let attempted = self.inner.count().saturating_add(buf.len());
            self.oversize = Some((attempted, MAX));
            return Err(ConfinedIoError::Oversize {
                count: attempted,
                max: MAX,
            }
            .into());
        }
        self.inner.read_exact(buf)
    }

    #[inline]
    fn read_raw_array<const LEN: usize>(&mut self) -> Result<[u8; LEN], IoError> {
        if LEN > self.inner.remaining() {
            let attempted = self.inner.count().saturating_add(LEN);
            self.oversize = Some((attempted, MAX));
            return Err(ConfinedIoError::Oversize {
                count: attempted,
                max: MAX,
            }
            .into());
        }
        let mut buf = [0u8; LEN];
        self.inner.read_exact(&mut buf)?;
        Ok(buf)
    }
}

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
///
/// The `#[doc(hidden)]` helper methods on this trait bridge `<T as StrictSerialize>::MaxLen` to a
/// concrete `const MAX: usize` generic parameter on [`ConfinedWriter`], [`ConfinedReader`], and
/// `Confined<Vec<u8>, 0, MAX>` in stable Rust without requiring `generic_const_exprs`.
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

    /// Computes the exact strict-encoded byte length of `val` using a zero-allocation
    /// `ConfinedWriter<NullIo, 0, MAX>`, returning [`SerializeError::Confinement`] if encoding
    /// exceeds [`Self::MAX_LEN`].
    #[doc(hidden)]
    fn serialized_len<T: StrictEncode + ?Sized>(val: &T) -> Result<usize, SerializeError>;

    /// Encodes `val` into an [`amplify_io::traits::Write`] sink wrapped in
    /// `ConfinedWriter<_, 0, MAX>`, failing with [`SerializeError::Confinement`] if the encoded
    /// representation exceeds [`Self::MAX_LEN`] and returning the exact number of bytes written.
    #[doc(hidden)]
    fn serialize_io<T: StrictEncode + ?Sized>(
        val: &T,
        write: impl IoWrite,
    ) -> Result<usize, SerializeError>;

    /// Encodes `val` into a `Vec<u8>` confined to `0..=Self::MAX_LEN` and finalizes it into
    /// [`Self::ConfinedBytes`].
    #[cfg(feature = "alloc")]
    #[doc(hidden)]
    fn to_serialized<T: StrictEncode + ?Sized>(
        val: &T,
    ) -> Result<Self::ConfinedBytes, SerializeError>;

    /// Decodes `T` from an in-memory byte slice bounded by [`Self::MAX_LEN`] and verifies that the
    /// entire slice was consumed, returning [`DeserializeError::DataNotEntirelyConsumed`] if any
    /// trailing bytes remain.
    #[doc(hidden)]
    fn from_serialized_slice<T: StrictDecode>(data: &[u8]) -> Result<T, DeserializeError>;

    /// Decodes a single self-delimited `T` value from an [`amplify_io::traits::Read`] stream
    /// wrapped in `ConfinedReader<_, 0, MAX>`, stopping immediately after `T` without probing for
    /// EOF or consuming subsequent stream bytes.
    #[doc(hidden)]
    fn decode_stream_io<T: StrictDecode>(read: impl IoRead) -> Result<T, DecodeError>;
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
        #[cfg(feature = "alloc")]
        {
            let writer = val.strict_encode(ConfinedWriter::<_, 0, MAX>::sink())?;
            Ok(writer.count())
        }
        #[cfg(not(feature = "alloc"))]
        {
            let mut writer = MaxLenWriter::<_, MAX> {
                inner: ConfinedWriter::sink(),
                oversize: None,
            };
            if let Err(err) = val.strict_encode(&mut writer) {
                return Err(match writer.oversize {
                    Some((len, max_len)) => {
                        SerializeError::Confinement(confined::Error::Oversize { len, max_len })
                    }
                    None => SerializeError::from(err),
                });
            }
            Ok(writer.inner.count())
        }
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
        #[cfg(feature = "alloc")]
        {
            let writer = ConfinedWriter::<_, 0, MAX>::new(write);
            let writer = val.strict_encode(writer)?;
            Ok(writer.count())
        }
        #[cfg(not(feature = "alloc"))]
        {
            let mut writer = MaxLenWriter::<_, MAX> {
                inner: ConfinedWriter::new(write),
                oversize: None,
            };
            if let Err(err) = val.strict_encode(&mut writer) {
                return Err(match writer.oversize {
                    Some((len, max_len)) => {
                        SerializeError::Confinement(confined::Error::Oversize { len, max_len })
                    }
                    None => SerializeError::from(err),
                });
            }
            Ok(writer.inner.count())
        }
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
        let writer = val.strict_encode(ConfinedWriter::<_, 0, MAX>::vec())?;
        Ok(writer.into_confined()?)
    }

    #[inline]
    fn from_serialized_slice<T: StrictDecode>(mut data: &[u8]) -> Result<T, DeserializeError> {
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
        #[cfg(feature = "alloc")]
        let me = {
            let mut reader = ConfinedReader::<_, 0, MAX>::new(&mut data);
            T::strict_decode(&mut reader)?
        };
        #[cfg(not(feature = "alloc"))]
        let me = {
            let mut reader = MaxLenReader::<_, MAX> {
                inner: ConfinedReader::new(&mut data),
                oversize: None,
            };
            T::strict_decode(&mut reader).map_err(|err| match reader.oversize {
                Some((len, max_len)) => {
                    DecodeError::Confinement(confined::Error::Oversize { len, max_len })
                }
                None => err,
            })?
        };
        if !data.is_empty() {
            return Err(DeserializeError::DataNotEntirelyConsumed);
        }
        Ok(me)
    }

    #[inline]
    fn decode_stream_io<T: StrictDecode>(read: impl IoRead) -> Result<T, DecodeError> {
        const {
            assert!(
                (MAX as u128) <= (u64::MAX as u128),
                "confined serialization larger than u64::MAX must not exist"
            );
        }
        #[cfg(feature = "alloc")]
        {
            let mut reader = ConfinedReader::<_, 0, MAX>::new(read);
            T::strict_decode(&mut reader)
        }
        #[cfg(not(feature = "alloc"))]
        {
            let mut reader = MaxLenReader::<_, MAX> {
                inner: ConfinedReader::new(read),
                oversize: None,
            };
            T::strict_decode(&mut reader).map_err(|err| match reader.oversize {
                Some((len, max_len)) => {
                    DecodeError::Confinement(confined::Error::Oversize { len, max_len })
                }
                None => err,
            })
        }
    }
}

/// Type alias for the confined byte buffer produced by [`StrictSerialize::to_strict_serialized`]
/// and accepted by [`StrictDeserialize::from_strict_serialized`].
#[cfg(feature = "alloc")]
pub type SerializedBytes<T> = <<T as StrictSerialize>::MaxLen as StrictMaxLen>::ConfinedBytes;

/// Bounded binary serialization of a value into byte slices, confined buffers, or output streams
/// enforced by [`Self::MaxLen`].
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

    /// Computes the exact strict-serialized byte length of `self` without allocating or buffering
    /// output, returning [`SerializeError::Confinement`] if it exceeds [`Self::MaxLen`].
    #[inline]
    fn strict_serialized_len(&self) -> Result<usize, SerializeError> {
        <Self::MaxLen as StrictMaxLen>::serialized_len(self)
    }

    /// Serializes `self` directly into the caller-provided byte slice `buf`, enforcing
    /// [`Self::MaxLen`] and returning the exact number of bytes written.
    ///
    /// Returns [`SerializeError::Confinement`] if the encoded representation exceeds
    /// [`Self::MaxLen`], or [`SerializeError::Io`] (`ErrorKind::WriteZero`) if `buf` is shorter
    /// than the encoded length.
    #[inline]
    fn strict_serialize_to_slice(&self, buf: &mut [u8]) -> Result<usize, SerializeError> {
        self.strict_serialize_io(buf)
    }

    /// Serializes `self` into an [`amplify_io::traits::Write`] stream bounded by [`Self::MaxLen`],
    /// returning the exact number of bytes written.
    ///
    /// Because strict-encoded values are self-delimited on the wire and writing does not emit an
    /// EOF marker, this method pairs with both whole-stream deserialization
    /// ([`StrictDeserialize::strict_deserialize_io`]) and continuous/pipelined stream decoding
    /// ([`StrictDeserialize::strict_decode_stream_io`]).
    #[inline]
    fn strict_serialize_io(&self, write: impl IoWrite) -> Result<usize, SerializeError> {
        <Self::MaxLen as StrictMaxLen>::serialize_io(self, write)
    }

    /// Serializes `self` into a newly allocated [`Confined`] byte vector bounded by
    /// [`Self::MaxLen`].
    #[cfg(feature = "alloc")]
    #[inline]
    fn to_strict_serialized(
        &self,
    ) -> Result<<Self::MaxLen as StrictMaxLen>::ConfinedBytes, SerializeError> {
        <Self::MaxLen as StrictMaxLen>::to_serialized(self)
    }

    /// Serializes `self` into a standard [`std::io::Write`] stream bounded by [`Self::MaxLen`],
    /// returning the exact number of bytes written.
    ///
    /// Because strict-encoded values are self-delimited on the wire and writing does not emit an
    /// EOF marker, this method pairs with both whole-stream deserialization
    /// ([`StrictDeserialize::strict_deserialize`]) and continuous/pipelined stream decoding
    /// ([`StrictDeserialize::strict_decode_stream`]).
    #[cfg(feature = "std")]
    #[inline]
    fn strict_serialize(&self, write: impl std::io::Write) -> Result<usize, SerializeError> {
        self.strict_serialize_io(StdIo::new(write))
    }
}

/// Bounded binary deserialization from byte buffers or streams enforced by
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
    /// Deserializes `Self` from a byte slice bounded by [`StrictSerialize::MaxLen`], rejecting any
    /// unconsumed trailing bytes with [`DeserializeError::DataNotEntirelyConsumed`].
    #[inline]
    fn from_strict_serialized_slice(data: &[u8]) -> Result<Self, DeserializeError> {
        <Self::MaxLen as StrictMaxLen>::from_serialized_slice(data)
    }

    /// Deserializes `Self` from an [`amplify_io::traits::Read`] stream within
    /// [`StrictSerialize::MaxLen`] bytes and probes the stream afterward to verify clean EOF,
    /// returning [`DeserializeError::DataNotEntirelyConsumed`] if any trailing bytes remain.
    ///
    /// Use [`Self::strict_decode_stream_io`] instead when reading from persistent sockets, pipes,
    /// or streams carrying multiple sequential messages.
    #[inline]
    fn strict_deserialize_io(mut read: impl IoRead) -> Result<Self, DeserializeError> {
        let me = Self::strict_decode_stream_io(&mut read)?;
        let mut probe = [0u8; 1];
        loop {
            match read.read(&mut probe) {
                Ok(0) => return Ok(me),
                Ok(_) => return Err(DeserializeError::DataNotEntirelyConsumed),
                Err(ref err) if err.kind() == ErrorKind::Interrupted => continue,
                Err(err) => return Err(err.into()),
            }
        }
    }

    /// Decodes a single self-delimited `Self` value from an [`amplify_io::traits::Read`] stream
    /// within [`StrictSerialize::MaxLen`] bytes, stopping immediately after `Self` without
    /// requiring EOF or consuming subsequent bytes from the stream.
    #[inline]
    fn strict_decode_stream_io(read: impl IoRead) -> Result<Self, DecodeError> {
        <Self::MaxLen as StrictMaxLen>::decode_stream_io(read)
    }

    /// Deserializes `Self` from an in-memory [`Confined`] byte vector bounded by
    /// [`StrictSerialize::MaxLen`], rejecting any unconsumed trailing bytes with
    /// [`DeserializeError::DataNotEntirelyConsumed`].
    #[cfg(feature = "alloc")]
    #[inline]
    fn from_strict_serialized(
        ast_data: <Self::MaxLen as StrictMaxLen>::ConfinedBytes,
    ) -> Result<Self, DeserializeError> {
        Self::from_strict_serialized_slice(ast_data.as_ref())
    }

    /// Deserializes `Self` from a [`std::io::Read`] stream within [`StrictSerialize::MaxLen`]
    /// bytes and probes the stream afterward to verify clean EOF, returning
    /// [`DeserializeError::DataNotEntirelyConsumed`] if any trailing bytes remain.
    ///
    /// Use [`Self::strict_decode_stream`] instead when reading from persistent sockets, pipes, or
    /// streams carrying multiple sequential messages.
    #[cfg(feature = "std")]
    #[inline]
    fn strict_deserialize(read: impl std::io::Read) -> Result<Self, DeserializeError> {
        Self::strict_deserialize_io(StdIo::new(read))
    }

    /// Decodes a single self-delimited `Self` value from a [`std::io::Read`] stream within
    /// [`StrictSerialize::MaxLen`] bytes, stopping immediately after `Self` without requiring EOF
    /// or consuming subsequent bytes from the stream.
    #[cfg(feature = "std")]
    #[inline]
    fn strict_decode_stream(read: impl std::io::Read) -> Result<Self, DecodeError> {
        Self::strict_decode_stream_io(StdIo::new(read))
    }
}
