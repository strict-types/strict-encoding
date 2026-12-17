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

pub use amplify::confined::{
    Alpha, AlphaCaps, AlphaCapsDash, AlphaCapsDot, AlphaCapsLodash, AlphaCapsNum, AlphaDash,
    AlphaDot, AlphaLodash, AlphaNum, AlphaNumDash, AlphaNumDot, AlphaNumLodash, AlphaSmall,
    AlphaSmallDash, AlphaSmallDot, AlphaSmallLodash, AsciiPrintable, AsciiSym, CharsetError, Dec,
    DecDot, HexDecCaps, HexDecSmall, InvalidRString, RString, RestrictedCharSet,
};
use amplify::num::{u1, u2, u3, u4, u5, u6, u7};

use crate::{
    DecodeError, IoError, StrictDecode, StrictEncode, StrictEnum, StrictSum, StrictType, TypeName,
    TypedRead, TypedWrite, LIB_NAME_STD,
};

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
    fn variant_name(&self) -> &'static str { Self::ALL_VARIANTS[self.as_byte() as usize].1 }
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

impl StrictType for AsciiPrintable {
    const STRICT_LIB_NAME: &'static str = LIB_NAME_STD;
}

impl StrictSum for AsciiPrintable {
    const ALL_VARIANTS: &'static [(u8, &'static str)] =
        AsciiSym::ALL_VARIANTS.split_at(0x20).1.split_at(0x7F - 0x20).0;

    #[inline]
    fn variant_name(&self) -> &'static str {
        Self::ALL_VARIANTS[(self.as_byte() - b' ') as usize].1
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

macro_rules! charset_enum {
    ($name:ident; $($group:ident),+ $(,)?) => {
        charset_enum!(@acc $name, [ $($group),+ ] -> []);
    };
    (@acc $name:ident, [] -> [ $( ($variant:ident, $vname:literal) ),+ $(,)? ]) => {
        impl StrictType for $name {
            const STRICT_LIB_NAME: &'static str = LIB_NAME_STD;
        }
        impl StrictSum for $name {
            const ALL_VARIANTS: &'static [(u8, &'static str)] = &[
                $( (Self::$variant as u8, $vname) ),+
            ];
            fn variant_name(&self) -> &'static str {
                match self {
                    $( Self::$variant => $vname, )+
                }
            }
        }
        impl StrictEnum for $name {}
        impl StrictEncode for $name {
            #[inline]
            fn strict_encode<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
                writer.write_enum(*self)
            }
        }
        impl StrictDecode for $name {
            #[inline]
            fn strict_decode(reader: &mut impl TypedRead) -> Result<Self, DecodeError> {
                reader.read_enum()
            }
        }
    };
    (@acc $name:ident, [ dot $(, $rest:ident)* ] -> [ $($acc:tt)* ]) => {
        charset_enum!(@acc $name, [ $($rest),* ] -> [ $($acc)* (Dot, "dot"), ]);
    };
    (@acc $name:ident, [ dash $(, $rest:ident)* ] -> [ $($acc:tt)* ]) => {
        charset_enum!(@acc $name, [ $($rest),* ] -> [ $($acc)* (Dash, "dash"), ]);
    };
    (@acc $name:ident, [ lodash $(, $rest:ident)* ] -> [ $($acc:tt)* ]) => {
        charset_enum!(@acc $name, [ $($rest),* ] -> [ $($acc)* (Lodash, "lodash"), ]);
    };
    (@acc $name:ident, [ digits $(, $rest:ident)* ] -> [ $($acc:tt)* ]) => {
        charset_enum!(@acc $name, [ $($rest),* ] -> [
            $($acc)*
            (Zero, "zero"),
            (One, "one"),
            (Two, "two"),
            (Three, "three"),
            (Four, "four"),
            (Five, "five"),
            (Six, "six"),
            (Seven, "seven"),
            (Eight, "eight"),
            (Nine, "nine"),
        ]);
    };
    (@acc $name:ident, [ hex_caps $(, $rest:ident)* ] -> [ $($acc:tt)* ]) => {
        charset_enum!(@acc $name, [ $($rest),* ] -> [
            $($acc)*
            (Ten, "ten"),
            (Eleven, "eleven"),
            (Twelve, "twelve"),
            (Thirteen, "thirteen"),
            (Fourteen, "fourteen"),
            (Fifteen, "fifteen"),
        ]);
    };
    (@acc $name:ident, [ hex_small $(, $rest:ident)* ] -> [ $($acc:tt)* ]) => {
        charset_enum!(@acc $name, [ $($rest),* ] -> [
            $($acc)*
            (Ten, "ten"),
            (Eleven, "eleven"),
            (Twelve, "twelve"),
            (Thirteen, "thirteen"),
            (Fourteen, "fourteen"),
            (Fifteen, "fifteen"),
        ]);
    };
    (@acc $name:ident, [ caps $(, $rest:ident)* ] -> [ $($acc:tt)* ]) => {
        charset_enum!(@acc $name, [ $($rest),* ] -> [
            $($acc)*
            (A, "_A"), (B, "_B"), (C, "_C"), (D, "_D"), (E, "_E"), (F, "_F"), (G, "_G"),
            (H, "_H"), (I, "_I"), (J, "_J"), (K, "_K"), (L, "_L"), (M, "_M"), (N, "_N"),
            (O, "_O"), (P, "_P"), (Q, "_Q"), (R, "_R"), (S, "_S"), (T, "_T"), (U, "_U"),
            (V, "_V"), (W, "_W"), (X, "_X"), (Y, "_Y"), (Z, "_Z"),
        ]);
    };
    (@acc $name:ident, [ small_upper $(, $rest:ident)* ] -> [ $($acc:tt)* ]) => {
        charset_enum!(@acc $name, [ $($rest),* ] -> [
            $($acc)*
            (A, "a"), (B, "b"), (C, "c"), (D, "d"), (E, "e"), (F, "f"), (G, "g"),
            (H, "h"), (I, "i"), (J, "j"), (K, "k"), (L, "l"), (M, "m"), (N, "n"),
            (O, "o"), (P, "p"), (Q, "q"), (R, "r"), (S, "s"), (T, "t"), (U, "u"),
            (V, "v"), (W, "w"), (X, "x"), (Y, "y"), (Z, "z"),
        ]);
    };
    (@acc $name:ident, [ small $(, $rest:ident)* ] -> [ $($acc:tt)* ]) => {
        charset_enum!(@acc $name, [ $($rest),* ] -> [
            $($acc)*
            (a, "a"), (b, "b"), (c, "c"), (d, "d"), (e, "e"), (f, "f"), (g, "g"),
            (h, "h"), (i, "i"), (j, "j"), (k, "k"), (l, "l"), (m, "m"), (n, "n"),
            (o, "o"), (p, "p"), (q, "q"), (r, "r"), (s, "s"), (t, "t"), (u, "u"),
            (v, "v"), (w, "w"), (x, "x"), (y, "y"), (z, "z"),
        ]);
    };
}

charset_enum!(AlphaCaps; caps);
charset_enum!(AlphaCapsDot; dot, caps);
charset_enum!(AlphaCapsDash; dash, caps);
charset_enum!(AlphaCapsLodash; caps, lodash);

charset_enum!(AlphaSmall; small_upper);
charset_enum!(AlphaSmallDot; dot, small_upper);
charset_enum!(AlphaSmallDash; dash, small_upper);
charset_enum!(AlphaSmallLodash; lodash, small_upper);

charset_enum!(Alpha; caps, small);
charset_enum!(AlphaDot; dot, caps, small);
charset_enum!(AlphaDash; dash, caps, small);
charset_enum!(AlphaLodash; caps, lodash, small);

charset_enum!(Dec; digits);
charset_enum!(DecDot; dot, digits);
charset_enum!(HexDecCaps; digits, hex_caps);
charset_enum!(HexDecSmall; digits, hex_small);

charset_enum!(AlphaCapsNum; digits, caps);
charset_enum!(AlphaNum; digits, caps, small);
charset_enum!(AlphaNumDot; dot, digits, caps, small);
charset_enum!(AlphaNumDash; dash, digits, caps, small);
charset_enum!(AlphaNumLodash; digits, caps, lodash, small);

#[cfg(test)]
mod test {
    use alloc::borrow::ToOwned;
    use alloc::format;
    use alloc::string::ToString;
    use core::str::FromStr;

    use super::*;
    use crate::test::encoding_roundtrip;
    use crate::StrictDumb;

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
