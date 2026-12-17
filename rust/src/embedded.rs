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

use alloc::boxed::Box;
use alloc::collections::{BTreeMap, BTreeSet, VecDeque};
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::num::{NonZeroU128, NonZeroU16, NonZeroU32, NonZeroU64, NonZeroU8};

use amplify::ascii::AsciiString;
use amplify::confined::{self, Confined};
use amplify::num::{i1024, i256, i512, u1024, u24, u256, u40, u48, u512, u56};
use amplify::{Array, Wrapper};

use crate::stl::AsciiSym;
use crate::{
    DecodeError, DefineUnion, IoError, Primitive, RString, ReadRaw, ReadTuple, ReadUnion,
    RestrictedCharSet, Sizing, StrictDecode, StrictDumb, StrictEncode, StrictProduct, StrictStruct,
    StrictSum, StrictTuple, StrictType, StrictUnion, TypeName, TypedRead, TypedWrite, WriteRaw,
    WriteTuple, WriteUnion, LIB_EMBEDDED,
};

#[inline]
fn read_confined_len<const MIN_LEN: usize, const MAX_LEN: usize>(
    reader: &mut (impl ReadRaw + ?Sized),
) -> Result<usize, DecodeError> {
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

pub trait DecodeRawLe: Sized {
    fn decode_raw_le(reader: &mut (impl ReadRaw + ?Sized)) -> Result<Self, DecodeError>;
}

#[derive(
    Wrapper, WrapperMut, Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug, Default, From
)]
#[wrapper(Display, FromStr, Octal, BitOps)]
#[wrapper_mut(BitAssign)]
#[derive(StrictType, StrictDecode)]
#[strict_type(lib = LIB_EMBEDDED, crate = crate)]
pub struct Byte(u8);

impl StrictEncode for Byte {
    #[inline]
    fn strict_encode<W: TypedWrite>(&self, mut writer: W) -> Result<W, IoError> {
        writer = writer.register_primitive(Primitive::BYTE);
        writer.raw_writer().write_raw::<1>([self.0])?;
        Ok(writer)
    }
}

impl StrictType for u8 {
    const STRICT_LIB_NAME: &'static str = LIB_EMBEDDED;
    const IS_U8: bool = true;
    #[inline]
    fn strict_name() -> Option<TypeName> { Some(tn!("U8")) }
}

impl StrictEncode for u8 {
    #[inline]
    fn strict_encode<W: TypedWrite>(&self, mut writer: W) -> Result<W, IoError> {
        writer = writer.register_primitive(Primitive::U8);
        writer.raw_writer().write_raw_array(self.to_le_bytes())?;
        Ok(writer)
    }

    #[inline]
    fn strict_encode_slice<W: TypedWrite, const MAX_LEN: usize>(
        slice: &[Self],
        mut writer: W,
    ) -> Result<W, IoError> {
        writer = writer.register_primitive(Primitive::U8);
        writer.raw_writer().write_raw::<MAX_LEN>(slice)?;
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
    fn strict_decode(reader: &mut impl TypedRead) -> Result<Self, DecodeError> {
        Self::decode_raw_le(reader.raw_reader())
    }

    #[inline]
    fn strict_decode_array<const LEN: usize>(
        reader: &mut impl TypedRead,
    ) -> Result<[Self; LEN], DecodeError> {
        reader.raw_reader().read_raw_array::<LEN>().map_err(DecodeError::from)
    }

    #[inline]
    fn strict_decode_vec<const MAX_LEN: usize>(
        reader: &mut impl TypedRead,
        len: usize,
    ) -> Result<Vec<Self>, DecodeError> {
        reader.raw_reader().read_raw::<MAX_LEN>(len).map_err(DecodeError::from)
    }
}

macro_rules! encode_num {
    ($ty:ty, $id:ident) => {
        impl $crate::StrictType for $ty {
            const STRICT_LIB_NAME: &'static str = $crate::LIB_EMBEDDED;
            #[inline]
            fn strict_name() -> Option<TypeName> { Some(tn!(stringify!($id))) }
        }
        impl $crate::StrictEncode for $ty {
            #[inline]
            fn strict_encode<W: TypedWrite>(&self, mut writer: W) -> Result<W, IoError> {
                writer = writer.register_primitive(Primitive::$id);
                writer.raw_writer().write_raw_array(self.to_le_bytes())?;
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
            fn strict_decode(reader: &mut impl TypedRead) -> Result<Self, DecodeError> {
                Self::decode_raw_le(reader.raw_reader())
            }
        }
    };
}

macro_rules! encode_nonzero {
    ($ty:ty, $p:ty, $id:ident) => {
        impl $crate::StrictType for $ty {
            const STRICT_LIB_NAME: &'static str = $crate::LIB_EMBEDDED;
            #[inline]
            fn strict_name() -> Option<TypeName> { Some(tn!(stringify!($id))) }
        }
        impl $crate::StrictEncode for $ty {
            #[inline]
            fn strict_encode<W: TypedWrite>(&self, mut writer: W) -> Result<W, IoError> {
                writer = writer.register_primitive(Primitive::$id);
                writer.raw_writer().write_raw_array(self.get().to_le_bytes())?;
                Ok(writer)
            }
        }
        impl $crate::StrictDecode for $ty {
            #[inline]
            fn strict_decode(reader: &mut impl TypedRead) -> Result<Self, DecodeError> {
                let buf = reader.raw_reader().read_raw_array::<{ Self::BITS as usize / 8 }>()?;
                let v = <$p>::from_le_bytes(buf);
                Self::new(v).ok_or(DecodeError::ZeroNatural)
            }
        }
    };
}

encode_num!(u16, U16);
encode_num!(u24, U24);
encode_num!(u32, U32);
encode_num!(u40, U40);
encode_num!(u48, U48);
encode_num!(u56, U56);
encode_num!(u64, U64);
encode_num!(u128, U128);
encode_num!(u256, U256);
encode_num!(u512, U512);
encode_num!(u1024, U1024);

encode_num!(i8, I8);
encode_num!(i16, I16);
encode_num!(i32, I32);
encode_num!(i64, I64);
encode_num!(i128, I128);
encode_num!(i256, I256);
encode_num!(i512, I512);
encode_num!(i1024, I1024);

encode_nonzero!(NonZeroU8, u8, N8);
encode_nonzero!(NonZeroU16, u16, N16);
encode_nonzero!(NonZeroU32, u32, N32);
encode_nonzero!(NonZeroU64, u64, N64);
encode_nonzero!(NonZeroU128, u128, N128);

impl<T> StrictType for Box<T>
where T: StrictType
{
    const STRICT_LIB_NAME: &'static str = T::STRICT_LIB_NAME;
}
impl<T> StrictSum for Box<T>
where T: StrictSum
{
    const ALL_VARIANTS: &'static [(u8, &'static str)] = T::ALL_VARIANTS;
    fn variant_name(&self) -> &'static str { self.as_ref().variant_name() }
}
impl<T> StrictProduct for Box<T> where T: Default + StrictProduct {}
impl<T> StrictUnion for Box<T> where T: Default + StrictUnion {}
impl<T> StrictTuple for Box<T>
where T: Default + StrictTuple
{
    const FIELD_COUNT: u8 = T::FIELD_COUNT;
}
impl<T> StrictStruct for Box<T>
where T: Default + StrictStruct
{
    const ALL_FIELDS: &'static [&'static str] = T::ALL_FIELDS;
}
impl<T> StrictEncode for Box<T>
where T: StrictEncode
{
    #[inline]
    fn strict_encode<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
        self.as_ref().strict_encode(writer)
    }
}
impl<T> StrictDecode for Box<T>
where T: StrictDecode
{
    #[inline]
    fn strict_decode(reader: &mut impl TypedRead) -> Result<Self, DecodeError> {
        T::strict_decode(reader).map(Box::new)
    }
}

impl<T> StrictType for Option<T>
where T: StrictType
{
    const STRICT_LIB_NAME: &'static str = LIB_EMBEDDED;
    fn strict_name() -> Option<TypeName> { None }
}
impl<T> StrictSum for Option<T>
where T: StrictType
{
    const ALL_VARIANTS: &'static [(u8, &'static str)] = &[(0u8, "none"), (1u8, "some")];
    #[inline]
    fn variant_name(&self) -> &'static str {
        match self {
            None => "none",
            Some(_) => "some",
        }
    }
}
impl<T> StrictUnion for Option<T> where T: StrictType {}
impl<T: StrictEncode + StrictDumb> StrictEncode for Option<T> {
    #[inline]
    fn strict_encode<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
        writer.write_union::<Self>(|u| {
            let u = u.define_unit(vname!("none")).define_newtype::<T>(vname!("some")).complete();

            Ok(match self {
                None => u.write_unit(vname!("none")),
                Some(val) => u.write_newtype(vname!("some"), val),
            }?
            .complete())
        })
    }
}
impl<T: StrictDecode> StrictDecode for Option<T> {
    #[inline]
    fn strict_decode(reader: &mut impl TypedRead) -> Result<Self, DecodeError> {
        reader.read_union(|field_name, u| match field_name.as_str() {
            "none" => Ok(None),
            "some" => u.read_tuple(|r| r.read_field().map(Some)),
            _ => unreachable!("unknown option field"),
        })
    }
}

impl StrictType for () {
    const STRICT_LIB_NAME: &'static str = LIB_EMBEDDED;
    fn strict_name() -> Option<TypeName> { None }
}
impl StrictEncode for () {
    #[inline]
    fn strict_encode<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
        Ok(writer.register_primitive(Primitive::UNIT))
    }
}
impl StrictDecode for () {
    #[inline]
    fn strict_decode(_reader: &mut impl TypedRead) -> Result<Self, DecodeError> { Ok(()) }
}

macro_rules! impl_tuple {
    ($count:literal : $( $idx:tt => $ty:ident ),+ ) => {
        impl<$( $ty: StrictType ),+> StrictType for ( $( $ty, )+ ) {
            const STRICT_LIB_NAME: &'static str = LIB_EMBEDDED;
            fn strict_name() -> Option<TypeName> { None }
        }
        impl<$( $ty: StrictType + Default ),+> StrictProduct for ( $( $ty, )+ ) {}
        impl<$( $ty: StrictType + Default ),+> StrictTuple for ( $( $ty, )+ ) {
            const FIELD_COUNT: u8 = $count;
        }
        impl<$( $ty: StrictEncode + Default ),+> StrictEncode for ( $( $ty, )+ ) {
            #[inline]
            fn strict_encode<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
                writer.write_tuple::<Self>(|w| {
                    Ok(w $( .write_field(&self.$idx)? )+ .complete())
                })
            }
        }
        impl<$( $ty: StrictDecode + Default ),+> StrictDecode for ( $( $ty, )+ ) {
            #[inline]
            fn strict_decode(reader: &mut impl TypedRead) -> Result<Self, DecodeError> {
                reader.read_tuple(|r| {
                    Ok(( $( { let v: $ty = r.read_field()?; v }, )+ ))
                })
            }
        }
    };
}

impl_tuple!(1: 0 => A);
impl_tuple!(2: 0 => A, 1 => B);
impl_tuple!(3: 0 => A, 1 => B, 2 => C);
impl_tuple!(4: 0 => A, 1 => B, 2 => C, 3 => D);
impl_tuple!(5: 0 => A, 1 => B, 2 => C, 3 => D, 4 => E);
impl_tuple!(6: 0 => A, 1 => B, 2 => C, 3 => D, 4 => E, 5 => F);
impl_tuple!(7: 0 => A, 1 => B, 2 => C, 3 => D, 4 => E, 5 => F, 6 => G);
impl_tuple!(8: 0 => A, 1 => B, 2 => C, 3 => D, 4 => E, 5 => F, 6 => G, 7 => H);
impl_tuple!(9: 0 => A, 1 => B, 2 => C, 3 => D, 4 => E, 5 => F, 6 => G, 7 => H, 8 => I);
impl_tuple!(10: 0 => A, 1 => B, 2 => C, 3 => D, 4 => E, 5 => F, 6 => G, 7 => H, 8 => I, 9 => J);
impl_tuple!(11: 0 => A, 1 => B, 2 => C, 3 => D, 4 => E, 5 => F, 6 => G, 7 => H, 8 => I, 9 => J, 10 => K);
impl_tuple!(12: 0 => A, 1 => B, 2 => C, 3 => D, 4 => E, 5 => F, 6 => G, 7 => H, 8 => I, 9 => J, 10 => K, 11 => L);

impl<T: StrictType + Copy + StrictDumb, const LEN: usize> StrictType for [T; LEN] {
    const STRICT_LIB_NAME: &'static str = LIB_EMBEDDED;
    fn strict_name() -> Option<TypeName> { None }
}
impl<T: StrictEncode + Copy + StrictDumb, const LEN: usize> StrictEncode for [T; LEN] {
    #[inline]
    fn strict_encode<W: TypedWrite>(&self, mut writer: W) -> Result<W, IoError> {
        let len_u16 = const {
            assert!(LEN <= u16::MAX as usize, "strict array length must not exceed u16::MAX");
            LEN as u16
        };
        writer = T::strict_encode_slice::<W, LEN>(self, writer)?;
        Ok(if T::IS_U8 {
            writer.register_array(&Byte::strict_dumb(), len_u16)
        } else {
            writer.register_array(&T::strict_dumb(), len_u16)
        })
    }
}
impl<T: StrictDecode + Copy + StrictDumb, const LEN: usize> StrictDecode for [T; LEN] {
    #[inline]
    fn strict_decode(reader: &mut impl TypedRead) -> Result<Self, DecodeError> {
        T::strict_decode_array::<LEN>(reader)
    }
}

impl<T: StrictType + StrictDumb + Copy, const LEN: usize, const REVERSE_STR: bool> StrictType
    for Array<T, LEN, REVERSE_STR>
{
    const STRICT_LIB_NAME: &'static str = LIB_EMBEDDED;
    fn strict_name() -> Option<TypeName> { None }
}
impl<T: StrictEncode + StrictDumb + Copy, const LEN: usize, const REVERSE_STR: bool> StrictEncode
    for Array<T, LEN, REVERSE_STR>
{
    #[inline]
    fn strict_encode<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
        self.as_inner().strict_encode(writer)
    }
}
impl<T: StrictDecode + StrictDumb + Copy, const LEN: usize, const REVERSE_STR: bool> StrictDecode
    for Array<T, LEN, REVERSE_STR>
{
    #[inline]
    fn strict_decode(reader: &mut impl TypedRead) -> Result<Self, DecodeError> {
        <[T; LEN]>::strict_decode(reader).map(Self::from_inner)
    }
}

impl<const MIN_LEN: usize, const MAX_LEN: usize> StrictType for Confined<String, MIN_LEN, MAX_LEN> {
    const STRICT_LIB_NAME: &'static str = LIB_EMBEDDED;
    fn strict_name() -> Option<TypeName> { None }
}
impl<const MIN_LEN: usize, const MAX_LEN: usize> StrictEncode
    for Confined<String, MIN_LEN, MAX_LEN>
{
    #[inline]
    fn strict_encode<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
        writer
            .register_unicode(Sizing::new(MIN_LEN as u64, MAX_LEN as u64))
            .write_string::<MAX_LEN>(self.as_bytes())
    }
}
impl<const MIN_LEN: usize, const MAX_LEN: usize> StrictDecode
    for Confined<String, MIN_LEN, MAX_LEN>
{
    #[inline]
    fn strict_decode(reader: &mut impl TypedRead) -> Result<Self, DecodeError> {
        let len = read_confined_len::<MIN_LEN, MAX_LEN>(reader.raw_reader())?;
        let bytes = reader.raw_reader().read_raw::<MAX_LEN>(len)?;
        let s = String::from_utf8(bytes)?;
        Confined::try_from(s).map_err(DecodeError::from)
    }
}

impl<const MIN_LEN: usize, const MAX_LEN: usize> StrictType
    for Confined<AsciiString, MIN_LEN, MAX_LEN>
{
    const STRICT_LIB_NAME: &'static str = LIB_EMBEDDED;
    fn strict_name() -> Option<TypeName> { None }
}
impl<const MIN_LEN: usize, const MAX_LEN: usize> StrictEncode
    for Confined<AsciiString, MIN_LEN, MAX_LEN>
{
    #[inline]
    fn strict_encode<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
        writer
            .register_list(&AsciiSym::strict_dumb(), Sizing::new(MIN_LEN as u64, MAX_LEN as u64))
            .write_string::<MAX_LEN>(self.as_bytes())
    }
}
impl<const MIN_LEN: usize, const MAX_LEN: usize> StrictDecode
    for Confined<AsciiString, MIN_LEN, MAX_LEN>
{
    #[inline]
    fn strict_decode(reader: &mut impl TypedRead) -> Result<Self, DecodeError> {
        let len = read_confined_len::<MIN_LEN, MAX_LEN>(reader.raw_reader())?;
        let bytes = reader.raw_reader().read_raw::<MAX_LEN>(len)?;
        let s = AsciiString::from_ascii(bytes).map_err(|err| err.ascii_error())?;
        Confined::try_from(s).map_err(DecodeError::from)
    }
}

impl<C1: RestrictedCharSet, C: RestrictedCharSet, const MIN_LEN: usize, const MAX_LEN: usize>
    StrictType for RString<C1, C, MIN_LEN, MAX_LEN>
{
    const STRICT_LIB_NAME: &'static str = LIB_EMBEDDED;
    fn strict_name() -> Option<TypeName> { None }
}
impl<C1: RestrictedCharSet, C: RestrictedCharSet, const MIN_LEN: usize, const MAX_LEN: usize>
    StrictDumb for RString<C1, C, MIN_LEN, MAX_LEN>
{
    fn strict_dumb() -> Self {
        if MIN_LEN == 0 {
            return Self::try_from(&[][..]).expect("dumb empty RString");
        }
        let mut bytes = Vec::with_capacity(MIN_LEN);
        bytes.push(C1::strict_dumb().into());
        bytes.resize(MIN_LEN, C::strict_dumb().into());
        Self::try_from(bytes).expect("dumb RString")
    }
}
impl<C1: RestrictedCharSet, C: RestrictedCharSet, const MIN_LEN: usize, const MAX_LEN: usize>
    StrictEncode for RString<C1, C, MIN_LEN, MAX_LEN>
{
    #[inline]
    fn strict_encode<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
        let sizing = Sizing::new(MIN_LEN as u64, MAX_LEN as u64);
        writer
            .register_rstring(&C::strict_dumb(), &C1::strict_dumb(), sizing)
            .write_string::<MAX_LEN>(self.as_bytes())
    }
}
impl<C1: RestrictedCharSet, C: RestrictedCharSet, const MIN_LEN: usize, const MAX_LEN: usize>
    StrictDecode for RString<C1, C, MIN_LEN, MAX_LEN>
{
    #[inline]
    fn strict_decode(reader: &mut impl TypedRead) -> Result<Self, DecodeError> {
        let bytes = reader.read_string::<MAX_LEN>()?;
        RString::try_from(bytes).map_err(|e| DecodeError::DataIntegrityError(e.to_string()))
    }
}

macro_rules! impl_confined_list {
    ($col:ident, $encode_body:expr) => {
        impl<T: StrictType, const MIN_LEN: usize, const MAX_LEN: usize> StrictType
            for Confined<$col<T>, MIN_LEN, MAX_LEN>
        {
            const STRICT_LIB_NAME: &'static str = LIB_EMBEDDED;
            fn strict_name() -> Option<TypeName> { None }
        }
        impl<T: StrictEncode + StrictDumb, const MIN_LEN: usize, const MAX_LEN: usize> StrictEncode
            for Confined<$col<T>, MIN_LEN, MAX_LEN>
        {
            #[inline]
            fn strict_encode<W: TypedWrite>(&self, mut writer: W) -> Result<W, IoError> {
                let sizing = Sizing::new(MIN_LEN as u64, MAX_LEN as u64);
                writer.raw_writer().write_raw_len::<MAX_LEN>(self.len())?;
                writer = ($encode_body)(self, writer)?;
                Ok(if T::IS_U8 {
                    writer.register_list(&Byte::strict_dumb(), sizing)
                } else {
                    writer.register_list(&T::strict_dumb(), sizing)
                })
            }
        }
        impl<T: StrictDecode, const MIN_LEN: usize, const MAX_LEN: usize> StrictDecode
            for Confined<$col<T>, MIN_LEN, MAX_LEN>
        {
            #[inline]
            fn strict_decode(reader: &mut impl TypedRead) -> Result<Self, DecodeError> {
                let len = read_confined_len::<MIN_LEN, MAX_LEN>(reader.raw_reader())?;
                let vec = T::strict_decode_vec::<MAX_LEN>(reader, len)?;
                Confined::try_from($col::from(vec)).map_err(DecodeError::from)
            }
        }
    };
}

impl_confined_list!(Vec, |col: &Confined<Vec<T>, MIN_LEN, MAX_LEN>, writer: W| {
    T::strict_encode_slice::<W, MAX_LEN>(col.as_slice(), writer)
});

impl_confined_list!(VecDeque, |col: &Confined<VecDeque<T>, MIN_LEN, MAX_LEN>, mut writer: W| {
    let (front, back) = col.as_slices();
    writer = T::strict_encode_slice::<W, MAX_LEN>(front, writer)?;
    T::strict_encode_slice::<W, MAX_LEN>(back, writer)
});

impl<T: StrictType + Ord, const MIN_LEN: usize, const MAX_LEN: usize> StrictType
    for Confined<BTreeSet<T>, MIN_LEN, MAX_LEN>
{
    const STRICT_LIB_NAME: &'static str = LIB_EMBEDDED;
    fn strict_name() -> Option<TypeName> { None }
}
impl<T: StrictEncode + Ord + StrictDumb, const MIN_LEN: usize, const MAX_LEN: usize> StrictEncode
    for Confined<BTreeSet<T>, MIN_LEN, MAX_LEN>
{
    #[inline]
    fn strict_encode<W: TypedWrite>(&self, mut writer: W) -> Result<W, IoError> {
        writer = writer.write_collection::<BTreeSet<T>, MIN_LEN, MAX_LEN>(self)?;
        Ok(writer.register_set(&T::strict_dumb(), Sizing::new(MIN_LEN as u64, MAX_LEN as u64)))
    }
}
impl<T: StrictDecode + Ord, const MIN_LEN: usize, const MAX_LEN: usize> StrictDecode
    for Confined<BTreeSet<T>, MIN_LEN, MAX_LEN>
{
    fn strict_decode(reader: &mut impl TypedRead) -> Result<Self, DecodeError> {
        let len = read_confined_len::<MIN_LEN, MAX_LEN>(reader.raw_reader())?;
        let mut col = BTreeSet::<T>::new();
        for _ in 0..len {
            let item = StrictDecode::strict_decode(reader)?;
            if matches!(col.last(), Some(last) if last > &item) {
                return Err(DecodeError::BrokenSetOrder);
            }
            if !col.insert(item) {
                return Err(DecodeError::RepeatedSetValue);
            }
        }
        Confined::try_from(col).map_err(DecodeError::from)
    }
}

impl<K: StrictType + Ord, V: StrictType, const MIN_LEN: usize, const MAX_LEN: usize> StrictType
    for Confined<BTreeMap<K, V>, MIN_LEN, MAX_LEN>
{
    const STRICT_LIB_NAME: &'static str = LIB_EMBEDDED;
    fn strict_name() -> Option<TypeName> { None }
}
impl<
        K: StrictEncode + Ord + StrictDumb,
        V: StrictEncode + StrictDumb,
        const MIN_LEN: usize,
        const MAX_LEN: usize,
    > StrictEncode for Confined<BTreeMap<K, V>, MIN_LEN, MAX_LEN>
{
    #[inline]
    fn strict_encode<W: TypedWrite>(&self, mut writer: W) -> Result<W, IoError> {
        writer.raw_writer().write_raw_len::<MAX_LEN>(self.len())?;
        for (k, v) in self {
            writer = k.strict_encode(writer)?;
            writer = v.strict_encode(writer)?;
        }
        Ok(writer.register_map(
            &K::strict_dumb(),
            &V::strict_dumb(),
            Sizing::new(MIN_LEN as u64, MAX_LEN as u64),
        ))
    }
}
impl<K: StrictDecode + Ord, V: StrictDecode, const MIN_LEN: usize, const MAX_LEN: usize>
    StrictDecode for Confined<BTreeMap<K, V>, MIN_LEN, MAX_LEN>
{
    fn strict_decode(reader: &mut impl TypedRead) -> Result<Self, DecodeError> {
        let len = read_confined_len::<MIN_LEN, MAX_LEN>(reader.raw_reader())?;
        let mut col = BTreeMap::new();
        for _ in 0..len {
            let key = StrictDecode::strict_decode(reader)?;
            let val = StrictDecode::strict_decode(reader)?;
            if matches!(col.last_key_value(), Some((last, _)) if last > &key) {
                return Err(DecodeError::BrokenMapOrder);
            }
            if col.insert(key, val).is_some() {
                return Err(DecodeError::RepeatedMapValue);
            }
        }
        Confined::try_from(col).map_err(DecodeError::from)
    }
}
