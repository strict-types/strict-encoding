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
use alloc::boxed::Box;
#[cfg(feature = "alloc")]
use alloc::collections::{BTreeMap, BTreeSet, VecDeque};
#[cfg(feature = "alloc")]
use alloc::string::String;
#[cfg(feature = "alloc")]
use alloc::vec::Vec;
#[cfg(feature = "alloc")]
use core::cmp::Ordering;
use core::num::{NonZeroU128, NonZeroU16, NonZeroU32, NonZeroU64, NonZeroU8};

#[cfg(feature = "alloc")]
use amplify::ascii::{AsciiCharset, AsciiString};
#[cfg(feature = "heapless")]
use amplify::confined::heapless;
#[cfg(any(feature = "alloc", feature = "heapless"))]
use amplify::confined::{self, Confined};
use amplify::num::{
    i1024, i256, i512, u1, u1024, u2, u24, u256, u3, u4, u40, u48, u5, u512, u56, u6, u7,
};
use amplify::{Array, Wrapper};
use confined_io::ConfinedIoError;

#[cfg(any(feature = "alloc", feature = "heapless"))]
use crate::traits::CountingReader;
#[cfg(feature = "alloc")]
use crate::traits::{decode_fixed_nonzero_vec, CountingWriter, STACK_ARRAY_LIMIT};
#[cfg(feature = "alloc")]
use crate::ErrorKind;
use crate::{DecodeError, IoError, ReadRaw, StrictDecode, StrictEncode, WriteRaw};

/// Reads a `MAX_LEN`-sized collection length prefix and verifies `MIN_LEN <= len <= MAX_LEN`.
#[cfg(any(feature = "alloc", feature = "heapless"))]
#[inline]
fn read_confined_len<const MIN_LEN: usize, const MAX_LEN: usize>(
    reader: &mut (impl ReadRaw + ?Sized),
) -> Result<usize, DecodeError> {
    const {
        assert!(MIN_LEN <= MAX_LEN, "invalid confinement bounds");
    }
    let len = reader.read_raw_len::<MAX_LEN>()?;
    if len < MIN_LEN {
        return Err(confined::Error::Undersize {
            len,
            min_len: MIN_LEN,
        }
        .into());
    }
    Ok(len)
}

/// Writes a `MAX_LEN`-sized byte-length prefix followed by `bytes` into `writer`.
#[cfg(any(feature = "alloc", feature = "heapless"))]
#[inline]
fn write_bytes<W: WriteRaw, const MAX_LEN: usize>(
    mut writer: W,
    bytes: &[u8],
) -> Result<W, IoError> {
    writer.write_raw_len::<MAX_LEN>(bytes.len())?;
    writer.write_raw::<MAX_LEN>(bytes)?;
    Ok(writer)
}

/// Decodes a fixed-width integer directly from little-endian wire bytes.
pub trait DecodeRawLe: Sized {
    /// Reads the exact fixed byte width of `Self` from `reader` and decodes it in little-endian
    /// byte order.
    fn decode_raw_le(reader: &mut (impl ReadRaw + ?Sized)) -> Result<Self, DecodeError>;
}

impl StrictEncode for bool {
    #[inline]
    fn strict_encode<W: WriteRaw>(&self, mut writer: W) -> Result<W, IoError> {
        writer.write_raw_array([u8::from(*self)])?;
        Ok(writer)
    }

    #[inline]
    fn strict_encode_slice<W: WriteRaw, const MAX_LEN: usize>(
        slice: &[Self],
        mut writer: W,
    ) -> Result<W, IoError> {
        if slice.len() > MAX_LEN {
            return Err(ConfinedIoError::Oversize {
                count: slice.len(),
                max: MAX_LEN,
            }
            .into());
        }
        for item in slice {
            writer.write_raw_array([u8::from(*item)])?;
        }
        Ok(writer)
    }
}

impl StrictDecode for bool {
    #[inline]
    fn strict_decode(reader: &mut impl ReadRaw) -> Result<Self, DecodeError> {
        match reader.read_raw_array::<1>()?[0] {
            0 => Ok(false),
            1 => Ok(true),
            v => Err(DecodeError::InvalidBool(v)),
        }
    }

    #[inline]
    fn strict_decode_array<const LEN: usize>(
        reader: &mut impl ReadRaw,
    ) -> Result<[Self; LEN], DecodeError> {
        #[cfg(feature = "alloc")]
        if LEN > STACK_ARRAY_LIMIT {
            let vec = Self::strict_decode_vec::<LEN>(reader, LEN)?;
            return Ok(<[Self; LEN]>::try_from(vec).unwrap_or_else(|_| unreachable!()));
        }
        let mut arr = [false; LEN];
        for slot in &mut arr {
            *slot = Self::strict_decode(reader)?;
        }
        Ok(arr)
    }

    #[cfg(feature = "alloc")]
    #[inline]
    fn strict_decode_vec<const MAX_LEN: usize>(
        reader: &mut impl ReadRaw,
        len: usize,
    ) -> Result<Vec<Self>, DecodeError> {
        decode_fixed_nonzero_vec::<Self, MAX_LEN>(reader, len)
    }
}

macro_rules! encode_subbyte_uint {
    ($ty:ty, $name:literal, $max:literal) => {
        impl $crate::StrictEncode for $ty {
            #[inline]
            fn strict_encode<W: WriteRaw>(&self, mut writer: W) -> Result<W, IoError> {
                writer.write_raw_array([self.to_u8()])?;
                Ok(writer)
            }

            #[inline]
            fn strict_encode_slice<W: WriteRaw, const MAX_LEN: usize>(
                slice: &[Self],
                mut writer: W,
            ) -> Result<W, IoError> {
                if slice.len() > MAX_LEN {
                    return Err(ConfinedIoError::Oversize {
                        count: slice.len(),
                        max: MAX_LEN,
                    }
                    .into());
                }
                for item in slice {
                    writer.write_raw_array([item.to_u8()])?;
                }
                Ok(writer)
            }
        }
        impl $crate::StrictDecode for $ty {
            #[inline]
            fn strict_decode(reader: &mut impl ReadRaw) -> Result<Self, DecodeError> {
                match reader.read_raw_array::<1>()?[0] {
                    v @ 0..=$max => Ok(<$ty>::with(v)),
                    v => Err(DecodeError::EnumTagNotKnown($name, v)),
                }
            }

            #[inline]
            fn strict_decode_array<const LEN: usize>(
                reader: &mut impl ReadRaw,
            ) -> Result<[Self; LEN], DecodeError> {
                #[cfg(feature = "alloc")]
                if LEN > STACK_ARRAY_LIMIT {
                    let vec = Self::strict_decode_vec::<LEN>(reader, LEN)?;
                    return Ok(<[Self; LEN]>::try_from(vec).unwrap_or_else(|_| unreachable!()));
                }
                let mut arr = [<$ty>::ZERO; LEN];
                for slot in &mut arr {
                    *slot = Self::strict_decode(reader)?;
                }
                Ok(arr)
            }

            #[cfg(feature = "alloc")]
            #[inline]
            fn strict_decode_vec<const MAX_LEN: usize>(
                reader: &mut impl ReadRaw,
                len: usize,
            ) -> Result<Vec<Self>, DecodeError> {
                decode_fixed_nonzero_vec::<Self, MAX_LEN>(reader, len)
            }
        }
    };
}

encode_subbyte_uint!(u1, "u1", 1);
encode_subbyte_uint!(u2, "u2", 3);
encode_subbyte_uint!(u3, "u3", 7);
encode_subbyte_uint!(u4, "u4", 15);
encode_subbyte_uint!(u5, "u5", 31);
encode_subbyte_uint!(u6, "u6", 63);
encode_subbyte_uint!(u7, "u7", 127);

impl StrictEncode for u8 {
    #[inline]
    fn strict_encode<W: WriteRaw>(&self, mut writer: W) -> Result<W, IoError> {
        writer.write_raw_array(self.to_le_bytes())?;
        Ok(writer)
    }

    #[inline]
    fn strict_encode_slice<W: WriteRaw, const MAX_LEN: usize>(
        slice: &[Self],
        mut writer: W,
    ) -> Result<W, IoError> {
        if slice.len() > MAX_LEN {
            return Err(ConfinedIoError::Oversize {
                count: slice.len(),
                max: MAX_LEN,
            }
            .into());
        }
        writer.write_raw::<MAX_LEN>(slice)?;
        Ok(writer)
    }
}

impl DecodeRawLe for u8 {
    #[inline]
    fn decode_raw_le(reader: &mut (impl ReadRaw + ?Sized)) -> Result<Self, DecodeError> {
        let buf = reader.read_raw_array::<1>()?;
        Ok(u8::from_le_bytes(buf))
    }
}

impl StrictDecode for u8 {
    #[inline]
    fn strict_decode(reader: &mut impl ReadRaw) -> Result<Self, DecodeError> {
        Self::decode_raw_le(reader)
    }

    #[inline]
    fn strict_decode_array<const LEN: usize>(
        reader: &mut impl ReadRaw,
    ) -> Result<[Self; LEN], DecodeError> {
        #[cfg(feature = "alloc")]
        if LEN > STACK_ARRAY_LIMIT {
            let vec = reader.read_raw::<LEN>(LEN)?;
            return Ok(<[Self; LEN]>::try_from(vec).unwrap_or_else(|_| unreachable!()));
        }
        reader.read_raw_array::<LEN>().map_err(DecodeError::from)
    }

    #[cfg(feature = "alloc")]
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
        reader.read_raw::<MAX_LEN>(len).map_err(DecodeError::from)
    }
}

macro_rules! encode_num {
    ($ty:ty) => {
        impl $crate::StrictEncode for $ty {
            #[inline]
            fn strict_encode<W: WriteRaw>(&self, mut writer: W) -> Result<W, IoError> {
                writer.write_raw_array(self.to_le_bytes())?;
                Ok(writer)
            }

            #[inline]
            fn strict_encode_slice<W: WriteRaw, const MAX_LEN: usize>(
                slice: &[Self],
                mut writer: W,
            ) -> Result<W, IoError> {
                if slice.len() > MAX_LEN {
                    return Err(ConfinedIoError::Oversize {
                        count: slice.len(),
                        max: MAX_LEN,
                    }
                    .into());
                }
                for item in slice {
                    writer.write_raw_array(item.to_le_bytes())?;
                }
                Ok(writer)
            }
        }
        impl $crate::DecodeRawLe for $ty {
            #[inline]
            fn decode_raw_le(reader: &mut (impl ReadRaw + ?Sized)) -> Result<Self, DecodeError> {
                let buf = reader.read_raw_array::<{ Self::BITS as usize / 8 }>()?;
                Ok(Self::from_le_bytes(buf))
            }
        }
        impl $crate::StrictDecode for $ty {
            #[inline]
            fn strict_decode(reader: &mut impl ReadRaw) -> Result<Self, DecodeError> {
                Self::decode_raw_le(reader)
            }

            #[inline]
            fn strict_decode_array<const LEN: usize>(
                reader: &mut impl ReadRaw,
            ) -> Result<[Self; LEN], DecodeError> {
                #[cfg(feature = "alloc")]
                if LEN.saturating_mul(Self::BITS as usize / 8) > STACK_ARRAY_LIMIT {
                    let vec = Self::strict_decode_vec::<LEN>(reader, LEN)?;
                    return Ok(<[Self; LEN]>::try_from(vec).unwrap_or_else(|_| unreachable!()));
                }
                let zero = Self::from_le_bytes([0u8; { Self::BITS as usize / 8 }]);
                let mut arr = [zero; LEN];
                for slot in &mut arr {
                    *slot = Self::decode_raw_le(reader)?;
                }
                Ok(arr)
            }

            #[cfg(feature = "alloc")]
            #[inline]
            fn strict_decode_vec<const MAX_LEN: usize>(
                reader: &mut impl ReadRaw,
                len: usize,
            ) -> Result<Vec<Self>, DecodeError> {
                decode_fixed_nonzero_vec::<Self, MAX_LEN>(reader, len)
            }
        }
    };
}

macro_rules! encode_nonzero {
    ($ty:ty, $p:ty) => {
        impl $crate::StrictEncode for $ty {
            #[inline]
            fn strict_encode<W: WriteRaw>(&self, mut writer: W) -> Result<W, IoError> {
                writer.write_raw_array(self.get().to_le_bytes())?;
                Ok(writer)
            }

            #[inline]
            fn strict_encode_slice<W: WriteRaw, const MAX_LEN: usize>(
                slice: &[Self],
                mut writer: W,
            ) -> Result<W, IoError> {
                if slice.len() > MAX_LEN {
                    return Err(ConfinedIoError::Oversize {
                        count: slice.len(),
                        max: MAX_LEN,
                    }
                    .into());
                }
                for item in slice {
                    writer.write_raw_array(item.get().to_le_bytes())?;
                }
                Ok(writer)
            }
        }
        impl $crate::StrictDecode for $ty {
            #[inline]
            fn strict_decode(reader: &mut impl ReadRaw) -> Result<Self, DecodeError> {
                let buf = reader.read_raw_array::<{ Self::BITS as usize / 8 }>()?;
                let v = <$p>::from_le_bytes(buf);
                Self::new(v).ok_or(DecodeError::ZeroNatural)
            }

            #[inline]
            fn strict_decode_array<const LEN: usize>(
                reader: &mut impl ReadRaw,
            ) -> Result<[Self; LEN], DecodeError> {
                #[cfg(feature = "alloc")]
                if LEN.saturating_mul(Self::BITS as usize / 8) > STACK_ARRAY_LIMIT {
                    let vec = Self::strict_decode_vec::<LEN>(reader, LEN)?;
                    return Ok(<[Self; LEN]>::try_from(vec).unwrap_or_else(|_| unreachable!()));
                }
                let one = Self::MIN;
                let mut arr = [one; LEN];
                for slot in &mut arr {
                    *slot = Self::strict_decode(reader)?;
                }
                Ok(arr)
            }

            #[cfg(feature = "alloc")]
            #[inline]
            fn strict_decode_vec<const MAX_LEN: usize>(
                reader: &mut impl ReadRaw,
                len: usize,
            ) -> Result<Vec<Self>, DecodeError> {
                decode_fixed_nonzero_vec::<Self, MAX_LEN>(reader, len)
            }
        }
    };
}

encode_num!(u16);
encode_num!(u24);
encode_num!(u32);
encode_num!(u40);
encode_num!(u48);
encode_num!(u56);
encode_num!(u64);
encode_num!(u128);
encode_num!(u256);
encode_num!(u512);
encode_num!(u1024);

encode_num!(i8);
encode_num!(i16);
encode_num!(i32);
encode_num!(i64);
encode_num!(i128);
encode_num!(i256);
encode_num!(i512);
encode_num!(i1024);

encode_nonzero!(NonZeroU8, u8);
encode_nonzero!(NonZeroU16, u16);
encode_nonzero!(NonZeroU32, u32);
encode_nonzero!(NonZeroU64, u64);
encode_nonzero!(NonZeroU128, u128);

#[cfg(feature = "alloc")]
impl<T: StrictEncode + ?Sized> StrictEncode for Box<T> {
    #[inline]
    fn strict_encode<W: WriteRaw>(&self, writer: W) -> Result<W, IoError> {
        self.as_ref().strict_encode(writer)
    }
}

#[cfg(feature = "alloc")]
impl<T: StrictDecode> StrictDecode for Box<T> {
    #[inline]
    fn strict_decode(reader: &mut impl ReadRaw) -> Result<Self, DecodeError> {
        T::strict_decode(reader).map(Box::new)
    }
}

impl<T: StrictEncode> StrictEncode for Option<T> {
    #[inline]
    fn strict_encode<W: WriteRaw>(&self, mut writer: W) -> Result<W, IoError> {
        match self {
            None => {
                writer.write_raw_array([0u8])?;
                Ok(writer)
            }
            Some(val) => {
                writer.write_raw_array([1u8])?;
                val.strict_encode(writer)
            }
        }
    }
}

impl<T: StrictDecode> StrictDecode for Option<T> {
    #[inline]
    fn strict_decode(reader: &mut impl ReadRaw) -> Result<Self, DecodeError> {
        match u8::strict_decode(reader)? {
            0 => Ok(None),
            1 => T::strict_decode(reader).map(Some),
            wrong => Err(DecodeError::UnionTagNotKnown("Option", wrong)),
        }
    }
}

impl StrictEncode for () {
    #[inline]
    fn strict_encode<W: WriteRaw>(&self, writer: W) -> Result<W, IoError> { Ok(writer) }
}

impl StrictDecode for () {
    #[inline]
    fn strict_decode(_reader: &mut impl ReadRaw) -> Result<Self, DecodeError> { Ok(()) }
}

macro_rules! impl_tuple {
    ($( $idx:tt => $ty:ident ),+ ) => {
        impl<$( $ty: StrictEncode ),+> StrictEncode for ( $( $ty, )+ ) {
            #[inline]
            fn strict_encode<W: WriteRaw>(&self, writer: W) -> Result<W, IoError> {
                $( let writer = self.$idx.strict_encode(writer)?; )+
                Ok(writer)
            }
        }
        impl<$( $ty: StrictDecode ),+> StrictDecode for ( $( $ty, )+ ) {
            #[inline]
            fn strict_decode(reader: &mut impl ReadRaw) -> Result<Self, DecodeError> {
                Ok(( $( $ty::strict_decode(reader)?, )+ ))
            }
        }
    };
}

impl_tuple!(0 => A);
impl_tuple!(0 => A, 1 => B);
impl_tuple!(0 => A, 1 => B, 2 => C);
impl_tuple!(0 => A, 1 => B, 2 => C, 3 => D);
impl_tuple!(0 => A, 1 => B, 2 => C, 3 => D, 4 => E);
impl_tuple!(0 => A, 1 => B, 2 => C, 3 => D, 4 => E, 5 => F);
impl_tuple!(0 => A, 1 => B, 2 => C, 3 => D, 4 => E, 5 => F, 6 => G);
impl_tuple!(0 => A, 1 => B, 2 => C, 3 => D, 4 => E, 5 => F, 6 => G, 7 => H);
impl_tuple!(0 => A, 1 => B, 2 => C, 3 => D, 4 => E, 5 => F, 6 => G, 7 => H, 8 => I);
impl_tuple!(0 => A, 1 => B, 2 => C, 3 => D, 4 => E, 5 => F, 6 => G, 7 => H, 8 => I, 9 => J);
impl_tuple!(0 => A, 1 => B, 2 => C, 3 => D, 4 => E, 5 => F, 6 => G, 7 => H, 8 => I, 9 => J, 10 => K);
impl_tuple!(0 => A, 1 => B, 2 => C, 3 => D, 4 => E, 5 => F, 6 => G, 7 => H, 8 => I, 9 => J, 10 => K, 11 => L);

impl<T: StrictEncode, const LEN: usize> StrictEncode for [T; LEN] {
    #[inline]
    fn strict_encode<W: WriteRaw>(&self, writer: W) -> Result<W, IoError> {
        const {
            assert!(
                LEN > 0 && LEN <= u16::MAX as usize,
                "strict array length must be in 1..=u16::MAX"
            );
        }
        T::strict_encode_slice::<W, LEN>(self, writer)
    }
}

impl<T: StrictDecode, const LEN: usize> StrictDecode for [T; LEN] {
    #[inline]
    fn strict_decode(reader: &mut impl ReadRaw) -> Result<Self, DecodeError> {
        const {
            assert!(
                LEN > 0 && LEN <= u16::MAX as usize,
                "strict array length must be in 1..=u16::MAX"
            );
        }
        T::strict_decode_array::<LEN>(reader)
    }
}

impl<T: StrictEncode, const LEN: usize, const REVERSE_STR: bool> StrictEncode
    for Array<T, LEN, REVERSE_STR>
{
    #[inline]
    fn strict_encode<W: WriteRaw>(&self, writer: W) -> Result<W, IoError> {
        self.as_inner().strict_encode(writer)
    }
}

impl<T: StrictDecode, const LEN: usize, const REVERSE_STR: bool> StrictDecode
    for Array<T, LEN, REVERSE_STR>
{
    #[inline]
    fn strict_decode(reader: &mut impl ReadRaw) -> Result<Self, DecodeError> {
        <[T; LEN]>::strict_decode(reader).map(Self::from_inner)
    }
}

#[cfg(feature = "alloc")]
impl<const MIN_LEN: usize, const MAX_LEN: usize> StrictEncode
    for Confined<String, MIN_LEN, MAX_LEN>
{
    #[inline]
    fn strict_encode<W: WriteRaw>(&self, writer: W) -> Result<W, IoError> {
        write_bytes::<W, MAX_LEN>(writer, self.as_bytes())
    }
}

#[cfg(feature = "alloc")]
impl<const MIN_LEN: usize, const MAX_LEN: usize> StrictDecode
    for Confined<String, MIN_LEN, MAX_LEN>
{
    #[inline]
    fn strict_decode(reader: &mut impl ReadRaw) -> Result<Self, DecodeError> {
        let len = read_confined_len::<MIN_LEN, MAX_LEN>(reader)?;
        let bytes = reader.read_raw::<MAX_LEN>(len)?;
        let s = String::from_utf8(bytes)?;
        Confined::try_from(s).map_err(DecodeError::from)
    }
}

#[cfg(feature = "alloc")]
impl<C: AsciiCharset, Rest: AsciiCharset, const MIN_LEN: usize, const MAX_LEN: usize> StrictEncode
    for Confined<AsciiString<C, Rest>, MIN_LEN, MAX_LEN>
{
    #[inline]
    fn strict_encode<W: WriteRaw>(&self, writer: W) -> Result<W, IoError> {
        write_bytes::<W, MAX_LEN>(writer, self.as_bytes())
    }
}

#[cfg(feature = "alloc")]
impl<C: AsciiCharset, Rest: AsciiCharset, const MIN_LEN: usize, const MAX_LEN: usize> StrictDecode
    for Confined<AsciiString<C, Rest>, MIN_LEN, MAX_LEN>
{
    #[inline]
    fn strict_decode(reader: &mut impl ReadRaw) -> Result<Self, DecodeError> {
        let len = read_confined_len::<MIN_LEN, MAX_LEN>(reader)?;
        let bytes = reader.read_raw::<MAX_LEN>(len)?;
        let s = AsciiString::<C, Rest>::from_utf8(bytes).map_err(|err| err.ascii_error())?;
        Confined::try_from(s).map_err(DecodeError::from)
    }
}

#[cfg(feature = "alloc")]
macro_rules! impl_confined_list {
    ($col:ident, $encode_body:expr) => {
        impl<T: StrictEncode, const MIN_LEN: usize, const MAX_LEN: usize> StrictEncode
            for Confined<$col<T>, MIN_LEN, MAX_LEN>
        {
            #[inline]
            fn strict_encode<W: WriteRaw>(&self, mut writer: W) -> Result<W, IoError> {
                writer.write_raw_len::<MAX_LEN>(self.len())?;
                ($encode_body)(self, writer)
            }
        }
        impl<T: StrictDecode, const MIN_LEN: usize, const MAX_LEN: usize> StrictDecode
            for Confined<$col<T>, MIN_LEN, MAX_LEN>
        {
            #[inline]
            fn strict_decode(reader: &mut impl ReadRaw) -> Result<Self, DecodeError> {
                let len = read_confined_len::<MIN_LEN, MAX_LEN>(reader)?;
                let vec = T::strict_decode_vec::<MAX_LEN>(reader, len)?;
                Confined::try_from($col::from(vec)).map_err(DecodeError::from)
            }
        }
    };
}

#[cfg(feature = "alloc")]
impl_confined_list!(Vec, |col: &Confined<Vec<T>, MIN_LEN, MAX_LEN>, writer: W| {
    T::strict_encode_slice::<W, MAX_LEN>(col.as_slice(), writer)
});

#[cfg(feature = "alloc")]
impl_confined_list!(VecDeque, |col: &Confined<VecDeque<T>, MIN_LEN, MAX_LEN>, mut writer: W| {
    let (front, back) = col.as_slices();
    writer = T::strict_encode_slice::<W, MAX_LEN>(front, writer)?;
    T::strict_encode_slice::<W, MAX_LEN>(back, writer)
});

#[cfg(feature = "alloc")]
impl<T: StrictEncode + Ord, const MIN_LEN: usize, const MAX_LEN: usize> StrictEncode
    for Confined<BTreeSet<T>, MIN_LEN, MAX_LEN>
{
    #[inline]
    fn strict_encode<W: WriteRaw>(&self, mut writer: W) -> Result<W, IoError> {
        writer.write_raw_len::<MAX_LEN>(self.len())?;
        if self.is_empty() {
            return Ok(writer);
        }
        let mut counting = CountingWriter {
            inner: writer,
            bytes_written: 0,
        };
        for item in self {
            let before = counting.bytes_written;
            counting = item.strict_encode(counting)?;
            if counting.bytes_written == before {
                return Err(IoError::from_kind(ErrorKind::InvalidInput));
            }
        }
        Ok(counting.inner)
    }
}

#[cfg(feature = "alloc")]
impl<T: StrictDecode + Ord, const MIN_LEN: usize, const MAX_LEN: usize> StrictDecode
    for Confined<BTreeSet<T>, MIN_LEN, MAX_LEN>
{
    fn strict_decode(reader: &mut impl ReadRaw) -> Result<Self, DecodeError> {
        let len = read_confined_len::<MIN_LEN, MAX_LEN>(reader)?;
        let mut col = BTreeSet::<T>::new();
        let mut counting = CountingReader {
            inner: reader,
            bytes_read: 0,
        };
        for _ in 0..len {
            let before = counting.bytes_read;
            let item = StrictDecode::strict_decode(&mut counting)?;
            if counting.bytes_read == before {
                return Err(DecodeError::DataIntegrityError(
                    "zero-sized wire element is not allowed in variable-length collections",
                ));
            }
            if let Some(last) = col.last() {
                match last.cmp(&item) {
                    Ordering::Greater => return Err(DecodeError::BrokenSetOrder),
                    Ordering::Equal => return Err(DecodeError::RepeatedSetValue),
                    Ordering::Less => {}
                }
            }
            if !col.insert(item) {
                return Err(DecodeError::RepeatedSetValue);
            }
        }
        Confined::try_from(col).map_err(DecodeError::from)
    }
}

#[cfg(feature = "alloc")]
impl<K: StrictEncode + Ord, V: StrictEncode, const MIN_LEN: usize, const MAX_LEN: usize>
    StrictEncode for Confined<BTreeMap<K, V>, MIN_LEN, MAX_LEN>
{
    #[inline]
    fn strict_encode<W: WriteRaw>(&self, mut writer: W) -> Result<W, IoError> {
        writer.write_raw_len::<MAX_LEN>(self.len())?;
        if self.is_empty() {
            return Ok(writer);
        }
        let mut counting = CountingWriter {
            inner: writer,
            bytes_written: 0,
        };
        for (k, v) in self {
            let before = counting.bytes_written;
            counting = k.strict_encode(counting)?;
            counting = v.strict_encode(counting)?;
            if counting.bytes_written == before {
                return Err(IoError::from_kind(ErrorKind::InvalidInput));
            }
        }
        Ok(counting.inner)
    }
}

#[cfg(feature = "alloc")]
impl<K: StrictDecode + Ord, V: StrictDecode, const MIN_LEN: usize, const MAX_LEN: usize>
    StrictDecode for Confined<BTreeMap<K, V>, MIN_LEN, MAX_LEN>
{
    fn strict_decode(reader: &mut impl ReadRaw) -> Result<Self, DecodeError> {
        let len = read_confined_len::<MIN_LEN, MAX_LEN>(reader)?;
        let mut col = BTreeMap::<K, V>::new();
        let mut counting = CountingReader {
            inner: reader,
            bytes_read: 0,
        };
        for _ in 0..len {
            let before = counting.bytes_read;
            let key = StrictDecode::strict_decode(&mut counting)?;
            if let Some((last, _)) = col.last_key_value() {
                match last.cmp(&key) {
                    Ordering::Greater => return Err(DecodeError::BrokenMapOrder),
                    Ordering::Equal => return Err(DecodeError::RepeatedMapValue),
                    Ordering::Less => {}
                }
            }
            let val = StrictDecode::strict_decode(&mut counting)?;
            if counting.bytes_read == before {
                return Err(DecodeError::DataIntegrityError(
                    "zero-sized wire element is not allowed in variable-length collections",
                ));
            }
            if col.insert(key, val).is_some() {
                return Err(DecodeError::RepeatedMapValue);
            }
        }
        Confined::try_from(col).map_err(DecodeError::from)
    }
}

#[cfg(feature = "heapless")]
impl<
        T: StrictEncode,
        const CAP: usize,
        L: heapless::LenType,
        const MIN_LEN: usize,
        const MAX_LEN: usize,
    > StrictEncode for Confined<heapless::Vec<T, CAP, L>, MIN_LEN, MAX_LEN>
{
    #[inline]
    fn strict_encode<W: WriteRaw>(&self, mut writer: W) -> Result<W, IoError> {
        writer.write_raw_len::<MAX_LEN>(self.len())?;
        T::strict_encode_slice::<W, MAX_LEN>(self.as_slice(), writer)
    }
}

#[cfg(feature = "heapless")]
impl<
        T: StrictDecode,
        const CAP: usize,
        L: heapless::LenType,
        const MIN_LEN: usize,
        const MAX_LEN: usize,
    > StrictDecode for Confined<heapless::Vec<T, CAP, L>, MIN_LEN, MAX_LEN>
{
    fn strict_decode(reader: &mut impl ReadRaw) -> Result<Self, DecodeError> {
        let len = read_confined_len::<MIN_LEN, MAX_LEN>(reader)?;
        if len > CAP {
            return Err(DecodeError::Confinement(confined::Error::CapacityExceeded { len: CAP }));
        }
        let mut col = heapless::Vec::<T, CAP, L>::new();
        let mut counting = CountingReader {
            inner: reader,
            bytes_read: 0,
        };
        for _ in 0..len {
            let before = counting.bytes_read;
            let item = T::strict_decode(&mut counting)?;
            if counting.bytes_read == before {
                return Err(DecodeError::DataIntegrityError(
                    "zero-sized wire element is not allowed in variable-length collections",
                ));
            }
            let cur_len = col.len();
            col.push(item).map_err(|_| {
                DecodeError::Confinement(confined::Error::CapacityExceeded { len: cur_len })
            })?;
        }
        Confined::try_from(col).map_err(DecodeError::from)
    }
}

#[cfg(feature = "heapless")]
impl<T: StrictEncode, const CAP: usize, const MIN_LEN: usize, const MAX_LEN: usize> StrictEncode
    for Confined<heapless::Deque<T, CAP>, MIN_LEN, MAX_LEN>
{
    #[inline]
    fn strict_encode<W: WriteRaw>(&self, mut writer: W) -> Result<W, IoError> {
        writer.write_raw_len::<MAX_LEN>(self.len())?;
        let (front, back) = self.as_slices();
        writer = T::strict_encode_slice::<W, MAX_LEN>(front, writer)?;
        T::strict_encode_slice::<W, MAX_LEN>(back, writer)
    }
}

#[cfg(feature = "heapless")]
impl<T: StrictDecode, const CAP: usize, const MIN_LEN: usize, const MAX_LEN: usize> StrictDecode
    for Confined<heapless::Deque<T, CAP>, MIN_LEN, MAX_LEN>
{
    fn strict_decode(reader: &mut impl ReadRaw) -> Result<Self, DecodeError> {
        let len = read_confined_len::<MIN_LEN, MAX_LEN>(reader)?;
        if len > CAP {
            return Err(DecodeError::Confinement(confined::Error::CapacityExceeded { len: CAP }));
        }
        let mut col = heapless::Deque::<T, CAP>::new();
        let mut counting = CountingReader {
            inner: reader,
            bytes_read: 0,
        };
        for _ in 0..len {
            let before = counting.bytes_read;
            let item = T::strict_decode(&mut counting)?;
            if counting.bytes_read == before {
                return Err(DecodeError::DataIntegrityError(
                    "zero-sized wire element is not allowed in variable-length collections",
                ));
            }
            let cur_len = col.len();
            col.push_back(item).map_err(|_| {
                DecodeError::Confinement(confined::Error::CapacityExceeded { len: cur_len })
            })?;
        }
        Confined::try_from(col).map_err(DecodeError::from)
    }
}

#[cfg(feature = "heapless")]
impl<const CAP: usize, L: heapless::LenType, const MIN_LEN: usize, const MAX_LEN: usize>
    StrictEncode for Confined<heapless::String<CAP, L>, MIN_LEN, MAX_LEN>
{
    #[inline]
    fn strict_encode<W: WriteRaw>(&self, writer: W) -> Result<W, IoError> {
        write_bytes::<W, MAX_LEN>(writer, self.as_bytes())
    }
}

#[cfg(feature = "heapless")]
impl<const CAP: usize, L: heapless::LenType, const MIN_LEN: usize, const MAX_LEN: usize>
    StrictDecode for Confined<heapless::String<CAP, L>, MIN_LEN, MAX_LEN>
{
    fn strict_decode(reader: &mut impl ReadRaw) -> Result<Self, DecodeError> {
        let len = read_confined_len::<MIN_LEN, MAX_LEN>(reader)?;
        if len > CAP {
            return Err(DecodeError::Confinement(confined::Error::CapacityExceeded { len: CAP }));
        }
        let mut bytes = heapless::Vec::<u8, CAP, L>::new();
        let mut rem = len;
        let mut chunk = [0u8; 256];
        while rem > 0 {
            let n = rem.min(chunk.len());
            reader.read_raw_buf::<MAX_LEN>(&mut chunk[..n])?;
            bytes.extend_from_slice(&chunk[..n]).map_err(|_| {
                DecodeError::Confinement(confined::Error::CapacityExceeded { len: CAP })
            })?;
            rem -= n;
        }
        let s = heapless::String::<CAP, L>::from_utf8(bytes)?;
        Confined::try_from(s).map_err(DecodeError::from)
    }
}
