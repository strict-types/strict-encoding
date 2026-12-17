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

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::borrow::Borrow;
use core::fmt::{self, Debug, Display, Formatter};
use core::marker::PhantomData;
use core::ops::Deref;
use core::str::FromStr;

use amplify::ascii::{AsAsciiStrError, AsciiChar, AsciiString, FromAsciiError};
use amplify::confined::{self, Confined};
use amplify::num::{u1, u2, u3, u4, u5, u6, u7};

use crate::{
    type_name, DecodeError, IoError, StrictDecode, StrictDumb, StrictEncode, StrictEnum, StrictSum,
    StrictType, TypeName, TypedRead, TypedWrite, VariantError, LIB_NAME_STD,
};

// TODO: Move RString and related ASCII types to amplify library

#[derive(Clone, Eq, PartialEq, Hash, Debug, Display, Error, From)]
#[display(doc_comments)]
pub enum InvalidRString {
    /// must contain at least one character.
    Empty,

    /// string '{0}' must not start with character '{1}'.
    DisallowedFirst(String, char),

    /// string '{0}' contains invalid character '{1}' at position {2}.
    InvalidChar(String, char, usize),

    #[from(AsAsciiStrError)]
    /// string contains non-ASCII character(s).
    NonAsciiChar,

    /// string has invalid length.
    #[from]
    Confinement(confined::Error),
}

impl<O> From<FromAsciiError<O>> for InvalidRString {
    fn from(_: FromAsciiError<O>) -> Self { InvalidRString::NonAsciiChar }
}

pub trait RestrictedCharSet:
    Copy + Into<u8> + TryFrom<u8, Error = VariantError<u8>> + Display + StrictEncode + StrictDumb
{
}

#[derive(Clone, Ord, PartialOrd, Eq, PartialEq, Hash)]
pub struct RString<
    C1: RestrictedCharSet,
    C: RestrictedCharSet = C1,
    const MIN: usize = 1,
    const MAX: usize = 255,
> {
    s: Confined<AsciiString, MIN, MAX>,
    first: PhantomData<C1>,
    rest: PhantomData<C>,
}

impl<C1: RestrictedCharSet, C: RestrictedCharSet, const MIN: usize, const MAX: usize> Deref
    for RString<C1, C, MIN, MAX>
{
    type Target = AsciiString;
    #[inline]
    fn deref(&self) -> &Self::Target { self.s.as_unconfined() }
}

impl<C1: RestrictedCharSet, C: RestrictedCharSet, const MIN: usize, const MAX: usize> AsRef<[u8]>
    for RString<C1, C, MIN, MAX>
{
    #[inline]
    fn as_ref(&self) -> &[u8] { self.s.as_bytes() }
}

impl<C1: RestrictedCharSet, C: RestrictedCharSet, const MIN: usize, const MAX: usize> AsRef<str>
    for RString<C1, C, MIN, MAX>
{
    #[inline]
    fn as_ref(&self) -> &str { self.s.as_str() }
}

impl<C1: RestrictedCharSet, C: RestrictedCharSet, const MIN: usize, const MAX: usize> Borrow<str>
    for RString<C1, C, MIN, MAX>
{
    #[inline]
    fn borrow(&self) -> &str { self.s.as_str() }
}

impl<C1: RestrictedCharSet, C: RestrictedCharSet, const MIN: usize, const MAX: usize> FromStr
    for RString<C1, C, MIN, MAX>
{
    type Err = InvalidRString;

    #[inline]
    fn from_str(s: &str) -> Result<Self, Self::Err> { Self::try_from(s.as_bytes()) }
}

impl<C1: RestrictedCharSet, C: RestrictedCharSet, const MIN: usize, const MAX: usize>
    From<&'static str> for RString<C1, C, MIN, MAX>
{
    /// Panics if the string contains invalid characters not matching
    /// [`RestrictedCharSet`] requirements or the string length is outside `MIN..=MAX`.
    fn from(s: &'static str) -> Self {
        Self::try_from(s.as_bytes()).expect("invalid static string")
    }
}

impl<C1: RestrictedCharSet, C: RestrictedCharSet, const MIN: usize, const MAX: usize>
    TryFrom<String> for RString<C1, C, MIN, MAX>
{
    type Error = InvalidRString;

    #[inline]
    fn try_from(s: String) -> Result<Self, Self::Error> { Self::try_from(s.as_bytes()) }
}

impl<C1: RestrictedCharSet, C: RestrictedCharSet, const MIN: usize, const MAX: usize>
    TryFrom<AsciiString> for RString<C1, C, MIN, MAX>
{
    type Error = InvalidRString;

    #[inline]
    fn try_from(ascii: AsciiString) -> Result<Self, InvalidRString> { ascii.as_bytes().try_into() }
}

impl<C1: RestrictedCharSet, C: RestrictedCharSet, const MIN: usize, const MAX: usize>
    TryFrom<Vec<u8>> for RString<C1, C, MIN, MAX>
{
    type Error = InvalidRString;

    #[inline]
    fn try_from(vec: Vec<u8>) -> Result<Self, InvalidRString> { vec.as_slice().try_into() }
}

impl<C1: RestrictedCharSet, C: RestrictedCharSet, const MIN: usize, const MAX: usize> TryFrom<&[u8]>
    for RString<C1, C, MIN, MAX>
{
    type Error = InvalidRString;

    fn try_from(bytes: &[u8]) -> Result<Self, InvalidRString> {
        if bytes.is_empty() && MIN == 0 {
            return Ok(Self {
                s: Confined::from_checked(AsciiString::new()),
                first: PhantomData,
                rest: PhantomData,
            });
        }
        let mut iter = bytes.iter();
        let Some(&first) = iter.next() else {
            return Err(InvalidRString::Empty);
        };
        if C1::try_from(first).is_err() {
            let utf8 = String::from_utf8_lossy(bytes);
            return Err(InvalidRString::DisallowedFirst(
                utf8.to_string(),
                utf8.chars().next().unwrap_or('?'),
            ));
        }
        if let Some(pos) = iter.position(|&ch| C::try_from(ch).is_err()) {
            let utf8 = String::from_utf8_lossy(bytes);
            return Err(InvalidRString::InvalidChar(
                utf8.to_string(),
                utf8.chars().nth(pos + 1).unwrap_or('?'),
                pos + 1,
            ));
        }
        let s = Confined::try_from(
            AsciiString::from_ascii(bytes).expect("not an ASCII character subset"),
        )?;
        Ok(Self {
            s,
            first: PhantomData,
            rest: PhantomData,
        })
    }
}

impl<C1: RestrictedCharSet, C: RestrictedCharSet, const MIN: usize, const MAX: usize>
    From<RString<C1, C, MIN, MAX>> for String
{
    #[inline]
    fn from(s: RString<C1, C, MIN, MAX>) -> Self { s.s.release().into() }
}

impl<C1: RestrictedCharSet, C: RestrictedCharSet, const MIN: usize, const MAX: usize> Debug
    for RString<C1, C, MIN, MAX>
{
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let c = type_name::<C>();
        let c1 = type_name::<C1>();
        let c = if c == c1 { c } else { format!("{c1}, {c}") };
        f.debug_tuple(&format!("RString<{c}[{MIN}..{MAX}]>")).field(&self.as_str()).finish()
    }
}

impl<C1: RestrictedCharSet, C: RestrictedCharSet, const MIN: usize, const MAX: usize> Display
    for RString<C1, C, MIN, MAX>
{
    #[inline]
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result { Display::fmt(&self.s, f) }
}

#[cfg(feature = "serde")]
mod _serde {
    use alloc::string::String;

    use serde::de::Error;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use super::*;

    impl<C1: RestrictedCharSet, C: RestrictedCharSet, const MIN: usize, const MAX: usize> Serialize
        for RString<C1, C, MIN, MAX>
    {
        fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
        where S: Serializer {
            serializer.serialize_str(self.as_str())
        }
    }

    impl<'de, C1: RestrictedCharSet, C: RestrictedCharSet, const MIN: usize, const MAX: usize>
        Deserialize<'de> for RString<C1, C, MIN, MAX>
    {
        fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
        where D: Deserializer<'de> {
            let s = String::deserialize(deserializer)?;
            Self::try_from(s).map_err(D::Error::custom)
        }
    }
}

#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug, Default)]
#[derive(StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = LIB_NAME_STD, tags = repr, into_u8, try_from_u8, crate = crate)]
#[repr(u8)]
pub enum Bool {
    #[default]
    False = 0,
    True = 1,
}

impl From<&bool> for Bool {
    #[inline]
    fn from(value: &bool) -> Self { Bool::from(*value) }
}
impl From<bool> for Bool {
    #[inline]
    fn from(value: bool) -> Self {
        match value {
            true => Bool::True,
            false => Bool::False,
        }
    }
}
impl From<&Bool> for bool {
    #[inline]
    fn from(value: &Bool) -> Self { bool::from(*value) }
}
impl From<Bool> for bool {
    #[inline]
    fn from(value: Bool) -> Self {
        match value {
            Bool::False => false,
            Bool::True => true,
        }
    }
}

impl StrictType for bool {
    const STRICT_LIB_NAME: &'static str = LIB_NAME_STD;
    #[inline]
    fn strict_name() -> Option<TypeName> { Some(tn!("Bool")) }
}
impl StrictEncode for bool {
    #[inline]
    fn strict_encode<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
        writer.write_enum::<Bool>(Bool::from(self))
    }
}
impl StrictDecode for bool {
    #[inline]
    fn strict_decode(reader: &mut impl TypedRead) -> Result<Self, DecodeError> {
        let v: Bool = reader.read_enum()?;
        Ok(bool::from(v))
    }
}

macro_rules! impl_u {
    ($ty:ident, $inner:ty, $( $no:ident )+) => {
        #[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug, Default)]
        #[derive(StrictType, StrictEncode, StrictDecode)]
        #[strict_type(lib = LIB_NAME_STD, tags = repr, into_u8, try_from_u8, crate = crate)]
        #[repr(u8)]
        pub enum $ty {
            #[default]
            $( $no ),+
        }

        impl StrictType for $inner {
            const STRICT_LIB_NAME: &'static str = LIB_NAME_STD;
            #[inline]
            fn strict_name() -> Option<TypeName> { Some(tn!(stringify!($ty))) }
        }
        impl StrictEncode for $inner {
            #[inline]
            fn strict_encode<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
                writer.write_enum::<$ty>($ty::try_from(self.to_u8())
                    .expect(concat!("broken ", stringify!($inner), " type guarantees")))
            }
        }
        impl StrictDecode for $inner {
            #[inline]
            fn strict_decode(reader: &mut impl TypedRead) -> Result<Self, DecodeError> {
                let v: $ty = reader.read_enum()?;
                Ok(<$inner>::with(v as u8))
            }
        }
    }
}

impl_u!(U1, u1, _0 _1);
impl_u!(U2, u2, _0 _1 _2 _3);
impl_u!(U3, u3, _0 _1 _2 _3 _4 _5 _6 _7);
impl_u!(U4, u4, _0 _1 _2 _3 _4 _5 _6 _7 _8 _9 _10 _11 _12 _13 _14 _15);
impl_u!(U5, u5, _0 _1 _2 _3 _4 _5 _6 _7 _8 _9
                _10 _11 _12 _13 _14 _15 _16 _17 _18 _19
                _20 _21 _22 _23 _24 _25 _26 _27 _28 _29
                _30 _31);
impl_u!(U6, u6, _0 _1 _2 _3 _4 _5 _6 _7 _8 _9
                _10 _11 _12 _13 _14 _15 _16 _17 _18 _19
                _20 _21 _22 _23 _24 _25 _26 _27 _28 _29
                _30 _31 _32 _33 _34 _35 _36 _37 _38 _39
                _40 _41 _42 _43 _44 _45 _46 _47 _48 _49
                _50 _51 _52 _53 _54 _55 _56 _57 _58 _59
                _60 _61 _62 _63);
impl_u!(U7, u7, _0 _1 _2 _3 _4 _5 _6 _7 _8 _9
                _10 _11 _12 _13 _14 _15 _16 _17 _18 _19
                _20 _21 _22 _23 _24 _25 _26 _27 _28 _29
                _30 _31 _32 _33 _34 _35 _36 _37 _38 _39
                _40 _41 _42 _43 _44 _45 _46 _47 _48 _49
                _50 _51 _52 _53 _54 _55 _56 _57 _58 _59
                _60 _61 _62 _63 _64 _65 _66 _67 _68 _69
                _70 _71 _72 _73 _74 _75 _76 _77 _78 _79
                _80 _81 _82 _83 _84 _85 _86 _87 _88 _89
                _90 _91 _92 _93 _94 _95 _96 _97 _98 _99
                _100 _101 _102 _103 _104 _105 _106 _107 _108 _109
                _110 _111 _112 _113 _114 _115 _116 _117 _118 _119
                _120 _121 _122 _123 _124 _125 _126 _127);

#[derive(Wrapper, WrapperMut, Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, From)]
#[wrapper(Deref, Display, Debug)]
#[wrapper_mut(DerefMut)]
#[derive(StrictDumb)]
#[strict_type(lib = LIB_NAME_STD, dumb = Self(AsciiChar::A), crate = crate)]
pub struct AsciiSym(AsciiChar);

impl From<AsciiSym> for u8 {
    #[inline]
    fn from(value: AsciiSym) -> Self { value.0.as_byte() }
}

impl TryFrom<u8> for AsciiSym {
    type Error = VariantError<u8>;

    #[inline]
    fn try_from(value: u8) -> Result<Self, Self::Error> {
        AsciiChar::from_ascii(value).map_err(|_| VariantError::with::<AsciiSym>(value)).map(Self)
    }
}
impl StrictType for AsciiSym {
    const STRICT_LIB_NAME: &'static str = LIB_NAME_STD;
    #[inline]
    fn strict_name() -> Option<TypeName> { Some(tn!("Ascii")) }
}
impl StrictSum for AsciiSym {
    const ALL_VARIANTS: &'static [(u8, &'static str)] = &[
        (b'\0', "nul"),
        (0x01, "soh"),
        (0x02, "stx"),
        (0x03, "etx"),
        (0x04, "eot"),
        (0x05, "enq"),
        (0x06, "ack"),
        (0x07, "bel"),
        (0x08, "bs"),
        (b'\t', "ht"),
        (b'\n', "lf"),
        (0x0b, "vt"),
        (0x0c, "ff"),
        (b'\r', "cr"),
        (0x0e, "so"),
        (0x0f, "si"),
        (0x10, "dle"),
        (0x11, "dc1"),
        (0x12, "dc2"),
        (0x13, "dc3"),
        (0x14, "dc4"),
        (0x15, "nack"),
        (0x16, "syn"),
        (0x17, "etb"),
        (0x18, "can"),
        (0x19, "em"),
        (0x1a, "sub"),
        (0x1b, "esc"),
        (0x1c, "fs"),
        (0x1d, "gs"),
        (0x1e, "rs"),
        (0x1f, "us"),
        (b' ', "space"),
        (b'!', "excl"),
        (b'"', "quotes"),
        (b'#', "hash"),
        (b'$', "dollar"),
        (b'%', "percent"),
        (b'&', "ampersand"),
        (b'\'', "apostrophe"),
        (b'(', "bracketL"),
        (b')', "bracketR"),
        (b'*', "asterisk"),
        (b'+', "plus"),
        (b',', "comma"),
        (b'-', "minus"),
        (b'.', "dot"),
        (b'/', "slash"),
        (b'0', "zero"),
        (b'1', "one"),
        (b'2', "two"),
        (b'3', "three"),
        (b'4', "four"),
        (b'5', "five"),
        (b'6', "six"),
        (b'7', "seven"),
        (b'8', "eight"),
        (b'9', "nine"),
        (b':', "colon"),
        (b';', "semiColon"),
        (b'<', "less"),
        (b'=', "equal"),
        (b'>', "greater"),
        (b'?', "question"),
        (b'@', "at"),
        (b'A', "_A"),
        (b'B', "_B"),
        (b'C', "_C"),
        (b'D', "_D"),
        (b'E', "_E"),
        (b'F', "_F"),
        (b'G', "_G"),
        (b'H', "_H"),
        (b'I', "_I"),
        (b'J', "_J"),
        (b'K', "_K"),
        (b'L', "_L"),
        (b'M', "_M"),
        (b'N', "_N"),
        (b'O', "_O"),
        (b'P', "_P"),
        (b'Q', "_Q"),
        (b'R', "_R"),
        (b'S', "_S"),
        (b'T', "_T"),
        (b'U', "_U"),
        (b'V', "_V"),
        (b'W', "_W"),
        (b'X', "_X"),
        (b'Y', "_Y"),
        (b'Z', "_Z"),
        (b'[', "sqBracketL"),
        (b'\\', "backSlash"),
        (b']', "sqBracketR"),
        (b'^', "caret"),
        (b'_', "lodash"),
        (b'`', "backtick"),
        (b'a', "a"),
        (b'b', "b"),
        (b'c', "c"),
        (b'd', "d"),
        (b'e', "e"),
        (b'f', "f"),
        (b'g', "g"),
        (b'h', "h"),
        (b'i', "i"),
        (b'j', "j"),
        (b'k', "k"),
        (b'l', "l"),
        (b'm', "m"),
        (b'n', "n"),
        (b'o', "o"),
        (b'p', "p"),
        (b'q', "q"),
        (b'r', "r"),
        (b's', "s"),
        (b't', "t"),
        (b'u', "u"),
        (b'v', "v"),
        (b'w', "w"),
        (b'x', "x"),
        (b'y', "y"),
        (b'z', "z"),
        (b'{', "cBracketL"),
        (b'|', "pipe"),
        (b'}', "cBracketR"),
        (b'~', "tilde"),
        (0x7f, "del"),
    ];
    #[inline]
    fn variant_name(&self) -> &'static str { Self::ALL_VARIANTS[self.0.as_byte() as usize].1 }
}
impl StrictEnum for AsciiSym {}
impl StrictEncode for AsciiSym {
    #[inline]
    fn strict_encode<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
        writer.write_enum(*self)
    }
}
impl StrictDecode for AsciiSym {
    #[inline]
    fn strict_decode(reader: &mut impl TypedRead) -> Result<Self, DecodeError> {
        reader.read_enum()
    }
}
impl RestrictedCharSet for AsciiSym {}

#[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug, Display)]
#[display(inner)]
#[derive(StrictDumb)]
#[strict_type(lib = LIB_NAME_STD, dumb = Self(AsciiChar::A), crate = crate)]
pub struct AsciiPrintable(AsciiChar);

impl Deref for AsciiPrintable {
    type Target = AsciiChar;
    #[inline]
    fn deref(&self) -> &Self::Target { &self.0 }
}

impl From<AsciiPrintable> for AsciiChar {
    #[inline]
    fn from(value: AsciiPrintable) -> Self { value.0 }
}

impl TryFrom<AsciiChar> for AsciiPrintable {
    type Error = VariantError<u8>;

    #[inline]
    fn try_from(value: AsciiChar) -> Result<Self, Self::Error> { Self::try_from(value.as_byte()) }
}

impl From<AsciiPrintable> for u8 {
    #[inline]
    fn from(value: AsciiPrintable) -> Self { value.0.as_byte() }
}

impl TryFrom<u8> for AsciiPrintable {
    type Error = VariantError<u8>;

    #[inline]
    fn try_from(value: u8) -> Result<Self, Self::Error> {
        if !matches!(value, b' '..=b'~') {
            return Err(VariantError::with::<AsciiPrintable>(value));
        }
        AsciiChar::from_ascii(value)
            .map_err(|_| VariantError::with::<AsciiPrintable>(value))
            .map(Self)
    }
}

impl StrictType for AsciiPrintable {
    const STRICT_LIB_NAME: &'static str = LIB_NAME_STD;
}

impl StrictSum for AsciiPrintable {
    const ALL_VARIANTS: &'static [(u8, &'static str)] =
        AsciiSym::ALL_VARIANTS.split_at(0x20).1.split_at(0x7F - 0x20).0;

    #[inline]
    fn variant_name(&self) -> &'static str {
        Self::ALL_VARIANTS[(self.0.as_byte() - b' ') as usize].1
    }
}
impl StrictEnum for AsciiPrintable {}
impl StrictEncode for AsciiPrintable {
    #[inline]
    fn strict_encode<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
        writer.write_enum(*self)
    }
}
impl StrictDecode for AsciiPrintable {
    #[inline]
    fn strict_decode(reader: &mut impl TypedRead) -> Result<Self, DecodeError> {
        reader.read_enum()
    }
}
impl RestrictedCharSet for AsciiPrintable {}

macro_rules! charset_enum {
    ($name:ident, dumb = $dumb:ident; $($group:ident),+ $(,)?) => {
        charset_enum!(@acc $name, $dumb, [ $($group),+ ] -> []);
    };
    (@acc $name:ident, $dumb:ident, [] -> [ $($variants:tt)* ]) => {
        #[allow(non_camel_case_types)]
        #[derive(Copy, Clone, Ord, PartialOrd, Eq, PartialEq, Hash, Debug)]
        #[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
        #[strict_type(
            lib = LIB_NAME_STD,
            tags = repr,
            into_u8,
            try_from_u8,
            dumb = Self::$dumb,
            crate = crate
        )]
        #[repr(u8)]
        pub enum $name {
            $($variants)*
        }

        impl Display for $name {
            #[inline]
            fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
                fmt::Write::write_char(f, *self as u8 as char)
            }
        }

        impl RestrictedCharSet for $name {}
    };
    (@acc $name:ident, $dumb:ident, [ dot $(, $rest:ident)* ] -> [ $($acc:tt)* ]) => {
        charset_enum!(@acc $name, $dumb, [ $($rest),* ] -> [
            $($acc)*
            Dot = b'.',
        ]);
    };
    (@acc $name:ident, $dumb:ident, [ dash $(, $rest:ident)* ] -> [ $($acc:tt)* ]) => {
        charset_enum!(@acc $name, $dumb, [ $($rest),* ] -> [
            $($acc)*
            Dash = b'-',
        ]);
    };
    (@acc $name:ident, $dumb:ident, [ lodash $(, $rest:ident)* ] -> [ $($acc:tt)* ]) => {
        charset_enum!(@acc $name, $dumb, [ $($rest),* ] -> [
            $($acc)*
            Lodash = b'_',
        ]);
    };
    (@acc $name:ident, $dumb:ident, [ digits $(, $rest:ident)* ] -> [ $($acc:tt)* ]) => {
        charset_enum!(@acc $name, $dumb, [ $($rest),* ] -> [
            $($acc)*
            Zero = b'0',
            One = b'1',
            Two = b'2',
            Three = b'3',
            Four = b'4',
            Five = b'5',
            Six = b'6',
            Seven = b'7',
            Eight = b'8',
            Nine = b'9',
        ]);
    };
    (@acc $name:ident, $dumb:ident, [ hex_caps $(, $rest:ident)* ] -> [ $($acc:tt)* ]) => {
        charset_enum!(@acc $name, $dumb, [ $($rest),* ] -> [
            $($acc)*
            Ten = b'A',
            Eleven = b'B',
            Twelve = b'C',
            Thirteen = b'D',
            Fourteen = b'E',
            Fifteen = b'F',
        ]);
    };
    (@acc $name:ident, $dumb:ident, [ hex_small $(, $rest:ident)* ] -> [ $($acc:tt)* ]) => {
        charset_enum!(@acc $name, $dumb, [ $($rest),* ] -> [
            $($acc)*
            Ten = b'a',
            Eleven = b'b',
            Twelve = b'c',
            Thirteen = b'd',
            Fourteen = b'e',
            Fifteen = b'f',
        ]);
    };
    (@acc $name:ident, $dumb:ident, [ caps $(, $rest:ident)* ] -> [ $($acc:tt)* ]) => {
        charset_enum!(@acc $name, $dumb, [ $($rest),* ] -> [
            $($acc)*
            #[strict_type(rename = "_A")] A = b'A',
            #[strict_type(rename = "_B")] B = b'B',
            #[strict_type(rename = "_C")] C = b'C',
            #[strict_type(rename = "_D")] D = b'D',
            #[strict_type(rename = "_E")] E = b'E',
            #[strict_type(rename = "_F")] F = b'F',
            #[strict_type(rename = "_G")] G = b'G',
            #[strict_type(rename = "_H")] H = b'H',
            #[strict_type(rename = "_I")] I = b'I',
            #[strict_type(rename = "_J")] J = b'J',
            #[strict_type(rename = "_K")] K = b'K',
            #[strict_type(rename = "_L")] L = b'L',
            #[strict_type(rename = "_M")] M = b'M',
            #[strict_type(rename = "_N")] N = b'N',
            #[strict_type(rename = "_O")] O = b'O',
            #[strict_type(rename = "_P")] P = b'P',
            #[strict_type(rename = "_Q")] Q = b'Q',
            #[strict_type(rename = "_R")] R = b'R',
            #[strict_type(rename = "_S")] S = b'S',
            #[strict_type(rename = "_T")] T = b'T',
            #[strict_type(rename = "_U")] U = b'U',
            #[strict_type(rename = "_V")] V = b'V',
            #[strict_type(rename = "_W")] W = b'W',
            #[strict_type(rename = "_X")] X = b'X',
            #[strict_type(rename = "_Y")] Y = b'Y',
            #[strict_type(rename = "_Z")] Z = b'Z',
        ]);
    };
    (@acc $name:ident, $dumb:ident, [ small_upper $(, $rest:ident)* ] -> [ $($acc:tt)* ]) => {
        charset_enum!(@acc $name, $dumb, [ $($rest),* ] -> [
            $($acc)*
            A = b'a', B = b'b', C = b'c', D = b'd', E = b'e', F = b'f', G = b'g',
            H = b'h', I = b'i', J = b'j', K = b'k', L = b'l', M = b'm', N = b'n',
            O = b'o', P = b'p', Q = b'q', R = b'r', S = b's', T = b't', U = b'u',
            V = b'v', W = b'w', X = b'x', Y = b'y', Z = b'z',
        ]);
    };
    (@acc $name:ident, $dumb:ident, [ small $(, $rest:ident)* ] -> [ $($acc:tt)* ]) => {
        charset_enum!(@acc $name, $dumb, [ $($rest),* ] -> [
            $($acc)*
            a = b'a', b = b'b', c = b'c', d = b'd', e = b'e', f = b'f', g = b'g',
            h = b'h', i = b'i', j = b'j', k = b'k', l = b'l', m = b'm', n = b'n',
            o = b'o', p = b'p', q = b'q', r = b'r', s = b's', t = b't', u = b'u',
            v = b'v', w = b'w', x = b'x', y = b'y', z = b'z',
        ]);
    };
}

charset_enum!(AlphaCaps, dumb = A; caps);
charset_enum!(AlphaCapsDot, dumb = Dot; dot, caps);
charset_enum!(AlphaCapsDash, dumb = Dash; dash, caps);
charset_enum!(AlphaCapsLodash, dumb = Lodash; caps, lodash);

charset_enum!(AlphaSmall, dumb = A; small_upper);
charset_enum!(AlphaSmallDot, dumb = Dot; dot, small_upper);
charset_enum!(AlphaSmallDash, dumb = Dash; dash, small_upper);
charset_enum!(AlphaSmallLodash, dumb = Lodash; lodash, small_upper);

charset_enum!(Alpha, dumb = A; caps, small);
charset_enum!(AlphaDot, dumb = Dot; dot, caps, small);
charset_enum!(AlphaDash, dumb = Dash; dash, caps, small);
charset_enum!(AlphaLodash, dumb = Lodash; caps, lodash, small);

charset_enum!(Dec, dumb = Zero; digits);
charset_enum!(DecDot, dumb = Dot; dot, digits);
charset_enum!(HexDecCaps, dumb = Zero; digits, hex_caps);
charset_enum!(HexDecSmall, dumb = Zero; digits, hex_small);

charset_enum!(AlphaCapsNum, dumb = A; digits, caps);
charset_enum!(AlphaNum, dumb = A; digits, caps, small);
charset_enum!(AlphaNumDot, dumb = Dot; dot, digits, caps, small);
charset_enum!(AlphaNumDash, dumb = Dash; dash, digits, caps, small);
charset_enum!(AlphaNumLodash, dumb = Lodash; digits, caps, lodash, small);

#[cfg(test)]
mod test {
    use alloc::borrow::ToOwned;

    use super::*;
    use crate::test::encoding_roundtrip;

    #[test]
    fn rstring_utf8() {
        let s = "Юникод";
        assert_eq!(
            RString::<AlphaCaps, Alpha, 1, 8>::from_str(s).unwrap_err(),
            InvalidRString::DisallowedFirst(s.to_owned(), 'Ю')
        );

        let s = "Uникод";
        assert_eq!(
            RString::<AlphaCaps, Alpha, 1, 8>::from_str(s).unwrap_err(),
            InvalidRString::InvalidChar(s.to_owned(), 'н', 1)
        );
    }

    #[test]
    fn ascii_printable_rejects_control_chars_and_roundtrips() {
        for b in 0u8..=0x1F {
            assert!(AsciiPrintable::try_from(b).is_err());
        }
        assert!(AsciiPrintable::try_from(0x7F).is_err());
        assert!(AsciiPrintable::try_from(0x80).is_err());
        assert!(RString::<AsciiPrintable>::try_from(&b"hello\n"[..]).is_err());
        assert!(RString::<AsciiPrintable>::try_from(&b"\0"[..]).is_err());

        for b in b' '..=b'~' {
            let ch = AsciiPrintable::try_from(b).unwrap();
            encoding_roundtrip(&ch);
        }
    }

    #[test]
    fn rstring_zero_min_len_and_debug() {
        type OptIdent = RString<AlphaCaps, AlphaNum, 0, 8>;
        let empty = OptIdent::strict_dumb();
        assert!(empty.is_empty());
        encoding_roundtrip(&empty);

        let val = RString::<AlphaCaps, AlphaNum, 1, 8>::from("Ab1");
        assert_eq!(format!("{val:?}"), "RString<AlphaCaps, AlphaNum[1..8]>(\"Ab1\")");
        let same = RString::<AlphaNum, AlphaNum, 1, 8>::from("Ab1");
        assert_eq!(format!("{same:?}"), "RString<AlphaNum[1..8]>(\"Ab1\")");
    }

    #[test]
    fn all_charsets_valid() {
        macro_rules! check_charset {
            ($($ty:ty),+ $(,)?) => {{
                $(
                    <$ty as StrictSum>::strict_check_variants();
                    let dumb = <$ty>::strict_dumb();
                    assert_eq!(dumb.to_string().as_bytes(), &[u8::from(dumb)]);
                    encoding_roundtrip(&dumb);
                )+
            }};
        }
        check_charset!(
            AsciiSym,
            AsciiPrintable,
            AlphaCaps,
            AlphaCapsDot,
            AlphaCapsDash,
            AlphaCapsLodash,
            AlphaSmall,
            AlphaSmallDot,
            AlphaSmallDash,
            AlphaSmallLodash,
            Alpha,
            AlphaDot,
            AlphaDash,
            AlphaLodash,
            Dec,
            DecDot,
            HexDecCaps,
            HexDecSmall,
            AlphaCapsNum,
            AlphaNum,
            AlphaNumDot,
            AlphaNumDash,
            AlphaNumLodash,
        );
    }
}
