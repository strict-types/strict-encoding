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
use amplify::io::{ConfinedIoError, ErrorKind, IoError};
#[cfg(feature = "std")]
use amplify::io::{ConfinedReader, ConfinedWriter, StdIo};
use amplify::num::u24;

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
const MAX_PREALLOC_BYTES: usize = 64 * 1024;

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
    /// Reads exactly `len` bytes (bounded by `MAX_LEN`) from the underlying source.
    fn read_raw<const MAX_LEN: usize>(&mut self, len: usize) -> Result<Vec<u8>, IoError>;

    /// Reads a fixed-size `LEN`-byte array from the underlying source.
    fn read_raw_array<const LEN: usize>(&mut self) -> Result<[u8; LEN], IoError>;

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
    fn read_raw<const MAX_LEN: usize>(&mut self, len: usize) -> Result<Vec<u8>, IoError> {
        (*self).read_raw::<MAX_LEN>(len)
    }

    #[inline]
    fn read_raw_array<const LEN: usize>(&mut self) -> Result<[u8; LEN], IoError> {
        (*self).read_raw_array::<LEN>()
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

struct CountingReader<'a, R: ReadRaw + ?Sized> {
    inner: &'a mut R,
    bytes_read: usize,
}

impl<R: ReadRaw + ?Sized> ReadRaw for CountingReader<'_, R> {
    #[inline]
    fn read_raw<const MAX_LEN: usize>(&mut self, len: usize) -> Result<Vec<u8>, IoError> {
        let buf = self.inner.read_raw::<MAX_LEN>(len)?;
        self.bytes_read = self.bytes_read.saturating_add(buf.len());
        Ok(buf)
    }

    #[inline]
    fn read_raw_array<const LEN: usize>(&mut self) -> Result<[u8; LEN], IoError> {
        let arr = self.inner.read_raw_array::<LEN>()?;
        self.bytes_read = self.bytes_read.saturating_add(LEN);
        Ok(arr)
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
        let vec = Self::strict_decode_vec::<LEN>(reader, LEN)?;
        Ok(<[Self; LEN]>::try_from(vec).unwrap_or_else(|_| unreachable!()))
    }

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
                return Err(DecodeError::DataIntegrityError(s!("zero-sized wire element is not \
                                                               allowed in variable-length \
                                                               collections")));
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

/// Whole-object confined serialization into byte buffers, streams, or files.
pub trait StrictSerialize: StrictEncode {
    /// Computes the exact strict-serialized byte length of `self`, failing if it exceeds `MAX`.
    fn strict_serialized_len<const MAX: usize>(&self) -> Result<usize, SerializeError> {
        let counter = StrictWriter::counter::<MAX>();
        Ok(self.strict_encode(counter)?.unbox().count())
    }

    /// Serializes `self` into an in-memory [`Confined`] byte vector of at most `MAX` bytes.
    fn to_strict_serialized<const MAX: usize>(
        &self,
    ) -> Result<Confined<Vec<u8>, 0, MAX>, SerializeError> {
        let ast_data = StrictWriter::in_memory::<MAX>();
        Ok(self.strict_encode(ast_data)?.unbox().into_confined()?)
    }

    /// Serializes `self` into a standard [`std::io::Write`] stream, enforcing a `MAX`-byte limit.
    #[cfg(feature = "std")]
    fn strict_serialize<const MAX: usize>(
        &self,
        write: impl std::io::Write,
    ) -> Result<(), SerializeError> {
        let writer = ConfinedWriter::<_, 0, MAX>::new(StdIo::new(write));
        self.strict_write(writer)?;
        Ok(())
    }

    /// Atomically serializes `self` to a file at `path`, enforcing a `MAX`-byte limit.
    ///
    /// Writes to a sibling temporary file in the same directory, flushes and `sync_all`s the file
    /// contents, and atomically renames it over `path`. If serialization or confinement fails
    /// mid-stream, any existing file at `path` remains untouched and the temporary file is removed.
    /// Note that atomic `rename` replaces a symlink at `path` rather than writing through it; use
    /// [`StrictSerialize::strict_serialize`] directly when writing to pipes, device nodes, or
    /// non-regular streams.
    #[cfg(feature = "std")]
    fn strict_serialize_to_file<const MAX: usize>(
        &self,
        path: impl AsRef<std::path::Path>,
    ) -> Result<(), SerializeError> {
        use core::sync::atomic::{AtomicU64, Ordering};
        use std::io::Write as _;

        static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

        struct TempFileGuard {
            path: Option<std::path::PathBuf>,
        }
        impl TempFileGuard {
            fn disarm(&mut self) { self.path = None; }
        }
        impl Drop for TempFileGuard {
            fn drop(&mut self) {
                if let Some(ref p) = self.path {
                    let _ = std::fs::remove_file(p);
                }
            }
        }

        let path = path.as_ref();
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| std::path::Path::new("."));
        let stem = path.file_name().and_then(|n| n.to_str()).unwrap_or("data");
        let pid = std::process::id();

        let (tmp_path, file) = loop {
            let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
            let candidate = parent.join(std::format!(".{stem}.strict-tmp.{pid}.{seq}"));
            match std::fs::OpenOptions::new().write(true).create_new(true).open(&candidate) {
                Ok(f) => break (candidate, f),
                Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(err) => return Err(err.into()),
            }
        };

        let mut guard = TempFileGuard {
            path: Some(tmp_path.clone()),
        };
        let mut writer = std::io::BufWriter::new(file);
        self.strict_serialize::<MAX>(&mut writer)?;
        writer.flush()?;
        let file = writer.into_inner().map_err(|e| e.into_error())?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&tmp_path, path)?;
        guard.disarm();
        Ok(())
    }
}

/// Whole-object confined deserialization from byte buffers, streams, or files.
pub trait StrictDeserialize: StrictDecode {
    /// Deserializes `Self` from an in-memory [`Confined`] byte vector, rejecting trailing bytes
    /// with [`DeserializeError::DataNotEntirelyConsumed`].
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

    /// Deserializes `Self` from a [`std::io::Read`] stream within `MAX` bytes, verifying the
    /// stream reaches EOF immediately afterward.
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

    /// Deserializes `Self` from the file at `path` within `MAX` bytes.
    #[cfg(feature = "std")]
    fn strict_deserialize_from_file<const MAX: usize>(
        path: impl AsRef<std::path::Path>,
    ) -> Result<Self, DeserializeError> {
        let file = std::fs::File::open(path)?;
        let reader = std::io::BufReader::new(file);
        Self::strict_deserialize::<MAX>(reader)
    }
}
