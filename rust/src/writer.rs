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

use amplify_io::traits::Write;
#[cfg(feature = "std")]
use amplify_io::StdIo;
use amplify_io::{Cursor, IoError, NullIo, WriteCounter};
use confined_io::{ConfinedIo, ConfinedIoError, ConfinedWriter};

use crate::WriteRaw;

/// Validates `slice.len() <= MAX_LEN` before writing all bytes to `writer`.
#[inline]
fn write_confined_slice<const MAX_LEN: usize>(
    writer: &mut impl Write,
    slice: &[u8],
) -> Result<(), IoError> {
    if slice.len() > MAX_LEN {
        return Err(ConfinedIoError::Oversize {
            count: slice.len(),
            max: MAX_LEN,
        }
        .into());
    }
    writer.write_all(slice)
}

impl<W: Write, const MIN: usize, const MAX: usize> WriteRaw for ConfinedWriter<W, MIN, MAX> {
    #[inline]
    fn write_raw<const MAX_LEN: usize>(&mut self, bytes: impl AsRef<[u8]>) -> Result<(), IoError> {
        write_confined_slice::<MAX_LEN>(self, bytes.as_ref())
    }

    #[inline]
    fn write_raw_array<const LEN: usize>(&mut self, raw: [u8; LEN]) -> Result<(), IoError> {
        self.write_all(&raw)
    }
}

impl<
        S: Write,
        const READ_MIN: usize,
        const READ_MAX: usize,
        const WRITE_MIN: usize,
        const WRITE_MAX: usize,
    > WriteRaw for ConfinedIo<S, READ_MIN, READ_MAX, WRITE_MIN, WRITE_MAX>
{
    #[inline]
    fn write_raw<const MAX_LEN: usize>(&mut self, bytes: impl AsRef<[u8]>) -> Result<(), IoError> {
        write_confined_slice::<MAX_LEN>(self, bytes.as_ref())
    }

    #[inline]
    fn write_raw_array<const LEN: usize>(&mut self, raw: [u8; LEN]) -> Result<(), IoError> {
        self.write_all(&raw)
    }
}

/// High-level wrapper around a [`WriteRaw`] byte sink used during strict encoding.
#[derive(Clone, Debug, From)]
pub struct StrictWriter<W: WriteRaw>(W);

#[cfg(feature = "alloc")]
impl StrictWriter<ConfinedWriter<Vec<u8>, 0, 0>> {
    /// Creates an in-memory [`StrictWriter`] backed by a growable `Vec<u8>` confined to `0..=MAX`
    /// bytes.
    #[inline]
    pub fn in_memory<const MAX: usize>() -> StrictWriter<ConfinedWriter<Vec<u8>, 0, MAX>> {
        StrictWriter(ConfinedWriter::vec())
    }
}

impl StrictWriter<ConfinedWriter<Cursor<[u8; 0]>, 0, 0>> {
    /// Creates a stack-allocated [`StrictWriter`] backed by `[u8; MAX]` inside a [`Cursor`],
    /// confined to `0..=MAX` bytes without requiring an allocator.
    ///
    /// # Stack Usage
    ///
    /// Because `[u8; MAX]` is allocated directly on the stack, avoid large `MAX` values on
    /// constrained or embedded stacks; prefer [`Self::slice`] or (`alloc`) [`Self::in_memory`]
    /// when `MAX` exceeds a few kilobytes.
    #[inline]
    pub fn buffer<const MAX: usize>() -> StrictWriter<ConfinedWriter<Cursor<[u8; MAX]>, 0, MAX>> {
        StrictWriter(ConfinedWriter::new(Cursor::new([0u8; MAX])))
    }
}

impl<'a> StrictWriter<ConfinedWriter<Cursor<&'a mut [u8]>, 0, 0>> {
    /// Creates a [`StrictWriter`] writing into caller-provided `buf` via [`Cursor`], confined to
    /// `0..=MAX` bytes without requiring an allocator.
    #[inline]
    pub fn slice<const MAX: usize>(
        buf: &'a mut [u8],
    ) -> StrictWriter<ConfinedWriter<Cursor<&'a mut [u8]>, 0, MAX>> {
        StrictWriter(ConfinedWriter::new(Cursor::new(buf)))
    }
}

impl StrictWriter<ConfinedWriter<WriteCounter<NullIo>, 0, 0>> {
    /// Creates a byte-counting [`StrictWriter`] wrapping `WriteCounter<NullIo>` that discards
    /// written bytes while enforcing a `0..=MAX` byte limit.
    #[inline]
    pub fn counter<const MAX: usize>() -> StrictWriter<ConfinedWriter<WriteCounter<NullIo>, 0, MAX>>
    {
        StrictWriter(ConfinedWriter::default())
    }
}

impl StrictWriter<ConfinedWriter<NullIo, 0, 0>> {
    /// Creates a zero-allocation sink [`StrictWriter`] backed by [`NullIo`] that discards written
    /// bytes while tracking byte count via [`ConfinedWriter::count`] and enforcing `0..=MAX`.
    #[inline]
    pub fn sink<const MAX: usize>() -> StrictWriter<ConfinedWriter<NullIo, 0, MAX>> {
        StrictWriter(ConfinedWriter::sink())
    }
}

impl<W: Write> StrictWriter<ConfinedWriter<W, 0, 0>> {
    /// Wraps an [`amplify_io::traits::Write`] stream in a [`StrictWriter`] confined to `0..=MAX`
    /// bytes.
    #[inline]
    pub fn stream<const MAX: usize>(writer: W) -> StrictWriter<ConfinedWriter<W, 0, MAX>> {
        StrictWriter(ConfinedWriter::new(writer))
    }
}

#[cfg(feature = "std")]
impl<W: std::io::Write> StrictWriter<ConfinedWriter<StdIo<W>, 0, 0>> {
    /// Wraps any [`std::io::Write`] stream in a [`StrictWriter`] confined to `0..=MAX` bytes via
    /// [`StdIo`].
    #[inline]
    pub fn std_stream<const MAX: usize>(
        writer: W,
    ) -> StrictWriter<ConfinedWriter<StdIo<W>, 0, MAX>> {
        StrictWriter(ConfinedWriter::new(StdIo::new(writer)))
    }
}

#[cfg(feature = "std")]
impl StrictWriter<ConfinedWriter<std::io::Stdout, 0, 0>> {
    /// Creates a [`StrictWriter`] writing to standard output (`stdout`) confined to `0..=MAX`
    /// bytes.
    #[inline]
    pub fn stdout<const MAX: usize>() -> StrictWriter<ConfinedWriter<std::io::Stdout, 0, MAX>> {
        StrictWriter(ConfinedWriter::new(std::io::stdout()))
    }
}

#[cfg(feature = "std")]
impl StrictWriter<ConfinedWriter<std::io::Stderr, 0, 0>> {
    /// Creates a [`StrictWriter`] writing to standard error (`stderr`) confined to `0..=MAX`
    /// bytes.
    #[inline]
    pub fn stderr<const MAX: usize>() -> StrictWriter<ConfinedWriter<std::io::Stderr, 0, MAX>> {
        StrictWriter(ConfinedWriter::new(std::io::stderr()))
    }
}

impl<W: WriteRaw> StrictWriter<W> {
    /// Wraps an arbitrary [`WriteRaw`] implementation in [`StrictWriter`].
    #[inline]
    pub fn with(writer: W) -> Self { Self(writer) }

    /// Unwraps this [`StrictWriter`], returning the inner [`WriteRaw`] sink (for example, to
    /// inspect [`ConfinedWriter::count`] or finalize into a `Confined` buffer).
    #[inline]
    pub fn unbox(self) -> W { self.0 }
}

impl<W: WriteRaw> WriteRaw for StrictWriter<W> {
    #[inline]
    fn write_raw<const MAX_LEN: usize>(&mut self, bytes: impl AsRef<[u8]>) -> Result<(), IoError> {
        self.0.write_raw::<MAX_LEN>(bytes)
    }

    #[inline]
    fn write_raw_array<const LEN: usize>(&mut self, raw: [u8; LEN]) -> Result<(), IoError> {
        self.0.write_raw_array::<LEN>(raw)
    }

    #[inline]
    fn write_raw_len<const MAX_LEN: usize>(&mut self, len: usize) -> Result<(), IoError> {
        self.0.write_raw_len::<MAX_LEN>(len)
    }
}
