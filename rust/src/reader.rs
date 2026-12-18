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
use alloc::vec::Vec;

use amplify_io::traits::Read;
#[cfg(feature = "alloc")]
use amplify_io::ErrorKind;
use amplify_io::{Cursor, IoError, ReadCounter, Repeat};
use confined_io::{ConfinedIoError, ConfinedReader};

use crate::{DecodeError, ReadRaw};

#[cfg(feature = "alloc")]
const MAX_PREALLOC: usize = 64 * 1024;

impl<R: Read, const MIN: usize, const MAX: usize> ReadRaw for ConfinedReader<R, MIN, MAX> {
    #[inline]
    fn read_raw_buf<const MAX_LEN: usize>(&mut self, buf: &mut [u8]) -> Result<(), IoError> {
        if buf.len() > MAX_LEN {
            return Err(ConfinedIoError::Oversize {
                count: buf.len(),
                max: MAX_LEN,
            }
            .into());
        }
        if buf.len() > self.remaining() {
            return Err(ConfinedIoError::Oversize {
                count: self.count().saturating_add(buf.len()),
                max: MAX,
            }
            .into());
        }
        self.read_exact(buf)
    }

    #[inline]
    fn read_raw_array<const LEN: usize>(&mut self) -> Result<[u8; LEN], IoError> {
        if LEN > self.remaining() {
            return Err(ConfinedIoError::Oversize {
                count: self.count().saturating_add(LEN),
                max: MAX,
            }
            .into());
        }
        let mut buf = [0u8; LEN];
        self.read_exact(&mut buf)?;
        Ok(buf)
    }

    #[cfg(feature = "alloc")]
    #[inline]
    fn read_raw<const MAX_LEN: usize>(&mut self, len: usize) -> Result<Vec<u8>, IoError> {
        if len > MAX_LEN {
            return Err(ConfinedIoError::Oversize {
                count: len,
                max: MAX_LEN,
            }
            .into());
        }
        if len > self.remaining() {
            return Err(ConfinedIoError::Oversize {
                count: self.count().saturating_add(len),
                max: MAX,
            }
            .into());
        }
        if len <= MAX_PREALLOC {
            let mut buf = Vec::new();
            buf.try_reserve_exact(len).map_err(|_| IoError::from_kind(ErrorKind::OutOfMemory))?;
            buf.resize(len, 0);
            self.read_exact(&mut buf)?;
            return Ok(buf);
        }
        let mut buf = Vec::new();
        let mut remaining = len;
        while remaining > 0 {
            let chunk = remaining.min(MAX_PREALLOC);
            buf.try_reserve(chunk).map_err(|_| IoError::from_kind(ErrorKind::OutOfMemory))?;
            let start = buf.len();
            buf.resize(start + chunk, 0);
            self.read_exact(&mut buf[start..])?;
            remaining -= chunk;
        }
        Ok(buf)
    }
}

/// High-level wrapper around a [`ReadRaw`] byte source used during strict decoding.
#[derive(Clone, Debug, From)]
pub struct StrictReader<R: ReadRaw>(R);

impl<T: AsRef<[u8]>> StrictReader<ConfinedReader<Cursor<T>, 0, 0>> {
    /// Creates an in-memory [`StrictReader`] over `data` confined to at most `MAX` bytes.
    #[inline]
    pub fn in_memory<const MAX: usize>(data: T) -> StrictReader<ConfinedReader<Cursor<T>, 0, MAX>> {
        StrictReader(ConfinedReader::cursor(data))
    }
}

impl<T: AsRef<[u8]>, const MAX: usize> StrictReader<ConfinedReader<Cursor<T>, 0, MAX>> {
    /// Consumes this [`StrictReader`] and returns the underlying [`Cursor`].
    #[inline]
    pub fn into_cursor(self) -> Cursor<T> { self.0.release() }
}

impl StrictReader<ConfinedReader<ReadCounter<Repeat>, 0, 0>> {
    /// Creates a byte-counting [`StrictReader`] backed by an infinite stream of `0x00` bytes,
    /// confined to `MAX` bytes.
    ///
    /// # Warning
    ///
    /// Because this reader supplies `0x00` for every byte read:
    /// - Decoding types that reject all-zero bytes — such as `NonZeroU*`, `Confined` collections or
    ///   restricted ASCII strings with `MIN_LEN > 0`, or enums/unions without tag `0` — will
    ///   **always fail** with a [`DecodeError`].
    /// - Sum types (`Option<T>`, enums, unions) will only exercise and measure the `0`-tag branch.
    #[inline]
    pub fn counter<const MAX: usize>() -> StrictReader<ConfinedReader<ReadCounter<Repeat>, 0, MAX>>
    {
        StrictReader(ConfinedReader::zeros())
    }
}

impl<R: Read> StrictReader<ConfinedReader<R, 0, 0>> {
    /// Wraps an [`amplify_io::traits::Read`] stream in a [`StrictReader`] confined to `MAX` bytes.
    #[inline]
    pub fn stream<const MAX: usize>(reader: R) -> StrictReader<ConfinedReader<R, 0, MAX>> {
        StrictReader(ConfinedReader::new(reader))
    }
}

impl<R: ReadRaw> StrictReader<R> {
    /// Wraps an arbitrary [`ReadRaw`] implementation in [`StrictReader`].
    #[inline]
    pub fn with(reader: R) -> Self { Self(reader) }

    /// Unwraps this [`StrictReader`], returning the inner [`ReadRaw`] source.
    #[inline]
    pub fn unbox(self) -> R { self.0 }
}

impl<R: ReadRaw> ReadRaw for StrictReader<R> {
    #[inline]
    fn read_raw_buf<const MAX_LEN: usize>(&mut self, buf: &mut [u8]) -> Result<(), IoError> {
        self.0.read_raw_buf::<MAX_LEN>(buf)
    }

    #[inline]
    fn read_raw_array<const LEN: usize>(&mut self) -> Result<[u8; LEN], IoError> {
        self.0.read_raw_array::<LEN>()
    }

    #[cfg(feature = "alloc")]
    #[inline]
    fn read_raw<const MAX_LEN: usize>(&mut self, len: usize) -> Result<Vec<u8>, IoError> {
        self.0.read_raw::<MAX_LEN>(len)
    }

    #[inline]
    fn read_raw_len<const MAX_LEN: usize>(&mut self) -> Result<usize, DecodeError> {
        self.0.read_raw_len::<MAX_LEN>()
    }
}
