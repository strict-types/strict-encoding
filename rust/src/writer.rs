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

use amplify::io::traits::Write;
use amplify::io::{ConfinedWriter, IoError, NullIo, WriteCounter};

use crate::WriteRaw;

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

impl<W: WriteRaw> WriteRaw for StrictWriter<W> {
    #[inline]
    fn write_raw<const MAX_LEN: usize>(&mut self, bytes: impl AsRef<[u8]>) -> Result<(), IoError> {
        self.0.write_raw::<MAX_LEN>(bytes)
    }

    #[inline]
    fn write_raw_array<const LEN: usize>(&mut self, raw: [u8; LEN]) -> Result<(), IoError> {
        self.0.write_raw_array::<LEN>(raw)
    }
}
