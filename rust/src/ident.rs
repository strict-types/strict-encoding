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

use alloc::borrow::{Borrow, Cow, ToOwned};
use alloc::string::String;
use core::fmt::{self, Debug, Display, Formatter};
use core::marker::PhantomData;
use core::ops::Deref;
use core::str::FromStr;

use crate::stl::{AlphaCapsLodash, AlphaLodash, AlphaNumLodash, AlphaSmallLodash};
use crate::{
    DecodeError, InvalidRString, IoError, RString, ReadTuple, RestrictedCharSet, Sizing,
    StrictDecode, StrictDumb, StrictEncode, StrictProduct, StrictTuple, StrictType, TypedRead,
    TypedWrite, LIB_EMBEDDED, STRICT_TYPES_LIB,
};

pub const IDENT_MAX_LEN: usize = 100;

const fn is_alpha_lodash(b: u8) -> bool { matches!(b, b'A'..=b'Z' | b'_' | b'a'..=b'z') }
const fn is_alpha_caps_lodash(b: u8) -> bool { matches!(b, b'A'..=b'Z' | b'_') }
const fn is_alpha_small_lodash(b: u8) -> bool { matches!(b, b'_' | b'a'..=b'z') }
const fn is_alphanum_lodash(b: u8) -> bool {
    matches!(b, b'0'..=b'9' | b'A'..=b'Z' | b'_' | b'a'..=b'z')
}

fn validate_ident<C1: RestrictedCharSet, C: RestrictedCharSet>(
    s: &str,
) -> Result<(), InvalidRString> {
    let bytes = s.as_bytes();
    let mut iter = bytes.iter();
    let Some(&first) = iter.next() else {
        return Err(InvalidRString::Empty);
    };
    if C1::try_from(first).is_err() {
        return Err(InvalidRString::DisallowedFirst(s.to_owned(), s.chars().next().unwrap_or('?')));
    }
    if let Some(pos) = iter.position(|&ch| C::try_from(ch).is_err()) {
        return Err(InvalidRString::InvalidChar(
            s.to_owned(),
            s.chars().nth(pos + 1).unwrap_or('?'),
            pos + 1,
        ));
    }
    if bytes.len() > IDENT_MAX_LEN {
        return Err(amplify::confined::Error::Oversize {
            len: bytes.len(),
            max_len: IDENT_MAX_LEN,
        }
        .into());
    }
    Ok(())
}

struct IdentStr<'a, C1: RestrictedCharSet, C: RestrictedCharSet>(&'a str, PhantomData<(C1, C)>);

impl<C1: RestrictedCharSet, C: RestrictedCharSet> StrictType for IdentStr<'_, C1, C> {
    const STRICT_LIB_NAME: &'static str = LIB_EMBEDDED;
    fn strict_name() -> Option<TypeName> { None }
}

impl<C1: RestrictedCharSet, C: RestrictedCharSet> StrictEncode for IdentStr<'_, C1, C> {
    #[inline]
    fn strict_encode<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
        let sizing = Sizing::new(1, IDENT_MAX_LEN as u64);
        writer
            .register_rstring(&C::strict_dumb(), &C1::strict_dumb(), sizing)
            .write_string::<IDENT_MAX_LEN>(self.0.as_bytes())
    }
}

macro_rules! define_ident {
    ($ty:ident, $c1:ty, $check_first:ident, $label:literal $(, $sub:ident)?) => {
        #[derive(Clone, Ord, PartialOrd, Eq, PartialEq, Hash)]
        pub struct $ty(Cow<'static, str>);

        impl $ty {
            #[inline]
            pub const fn from_static(s: &'static str) -> Self {
                let bytes = s.as_bytes();
                if bytes.is_empty() || bytes.len() > IDENT_MAX_LEN {
                    panic!(concat!("invalid ", $label, " length"));
                }
                if !$check_first(bytes[0]) {
                    panic!(concat!("invalid starting character in ", $label));
                }
                let mut i = 1;
                while i < bytes.len() {
                    if !is_alphanum_lodash(bytes[i]) {
                        panic!(concat!("invalid character in ", $label));
                    }
                    i += 1;
                }
                Self(Cow::Borrowed(s))
            }

            /// Returns string reference.
            #[inline]
            pub fn as_str(&self) -> &str { self.0.as_ref() }
        }

        impl Deref for $ty {
            type Target = str;
            #[inline]
            fn deref(&self) -> &Self::Target { self.as_str() }
        }

        impl AsRef<str> for $ty {
            #[inline]
            fn as_ref(&self) -> &str { self.as_str() }
        }

        impl AsRef<[u8]> for $ty {
            #[inline]
            fn as_ref(&self) -> &[u8] { self.as_str().as_bytes() }
        }

        impl Borrow<str> for $ty {
            #[inline]
            fn borrow(&self) -> &str { self.as_str() }
        }

        impl Display for $ty {
            #[inline]
            fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result { f.write_str(self.as_str()) }
        }

        impl Debug for $ty {
            fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
                f.debug_tuple(stringify!($ty)).field(&self.as_str()).finish()
            }
        }

        impl From<&'static str> for $ty {
            #[inline]
            fn from(s: &'static str) -> Self { Self::from_static(s) }
        }

        impl From<RString<$c1, AlphaNumLodash, 1, IDENT_MAX_LEN>> for $ty {
            #[inline]
            fn from(r: RString<$c1, AlphaNumLodash, 1, IDENT_MAX_LEN>) -> Self {
                Self(Cow::Owned(String::from(r)))
            }
        }

        impl From<$ty> for RString<$c1, AlphaNumLodash, 1, IDENT_MAX_LEN> {
            #[inline]
            fn from(ident: $ty) -> Self {
                RString::try_from(ident.as_str().as_bytes()).expect("valid identifier")
            }
        }

        impl From<$ty> for String {
            #[inline]
            fn from(ident: $ty) -> String { ident.0.into_owned() }
        }

        impl FromStr for $ty {
            type Err = InvalidRString;
            #[inline]
            fn from_str(s: &str) -> Result<Self, Self::Err> {
                validate_ident::<$c1, AlphaNumLodash>(s)?;
                Ok(Self(Cow::Owned(s.to_owned())))
            }
        }

        impl TryFrom<String> for $ty {
            type Error = InvalidRString;
            #[inline]
            fn try_from(s: String) -> Result<Self, Self::Error> {
                validate_ident::<$c1, AlphaNumLodash>(&s)?;
                Ok(Self(Cow::Owned(s)))
            }
        }

        impl StrictDumb for $ty {
            #[inline]
            fn strict_dumb() -> Self { Self(Cow::Borrowed("_")) }
        }

        impl StrictType for $ty {
            const STRICT_LIB_NAME: &'static str = STRICT_TYPES_LIB;
        }

        impl StrictProduct for $ty {}

        impl StrictTuple for $ty {
            const FIELD_COUNT: u8 = 1;
        }

        impl StrictEncode for $ty {
            #[inline]
            fn strict_encode<W: TypedWrite>(&self, writer: W) -> Result<W, IoError> {
                writer.write_newtype::<Self>(&IdentStr::<$c1, AlphaNumLodash>(
                    self.as_str(),
                    PhantomData,
                ))
            }
        }

        impl StrictDecode for $ty {
            #[inline]
            fn strict_decode(reader: &mut impl TypedRead) -> Result<Self, DecodeError> {
                reader.read_tuple(|r| {
                    r.read_field::<RString<$c1, AlphaNumLodash, 1, IDENT_MAX_LEN>>()
                        .map(Self::from)
                })
            }
        }

        #[cfg(feature = "serde")]
        impl serde::Serialize for $ty {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(self.as_str())
            }
        }

        #[cfg(feature = "serde")]
        impl<'de> serde::Deserialize<'de> for $ty {
            fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let s = String::deserialize(deserializer)?;
                Self::try_from(s).map_err(serde::de::Error::custom)
            }
        }

        $(
            define_ident!(@subtype $ty, $sub);
        )?
    };
    (@subtype $ty:ident, subtype) => {
        impl From<$ty> for Ident {
            #[inline]
            fn from(name: $ty) -> Self { Ident(name.0) }
        }

        impl $ty {
            /// Converts to identifier name.
            #[inline]
            pub fn to_ident(&self) -> Ident { Ident(self.0.clone()) }
            /// Converts into identifier name.
            #[inline]
            pub fn into_ident(self) -> Ident { Ident(self.0) }
        }
    };
}

define_ident!(Ident, AlphaLodash, is_alpha_lodash, "identifier");
define_ident!(TypeName, AlphaCapsLodash, is_alpha_caps_lodash, "type name", subtype);
define_ident!(FieldName, AlphaSmallLodash, is_alpha_small_lodash, "field name", subtype);
define_ident!(VariantName, AlphaSmallLodash, is_alpha_small_lodash, "variant name", subtype);
define_ident!(LibName, AlphaCapsLodash, is_alpha_caps_lodash, "library name", subtype);

#[cfg(test)]
mod test {
    use alloc::collections::BTreeSet;
    use alloc::string::String;
    use core::str::FromStr;

    use crate::test::encoding_roundtrip;
    use crate::{FieldName, Ident, LibName, TypeName, VariantName};

    const CONST_IDENT: Ident = ident!("valid_Ident_1");
    const CONST_TYPE: TypeName = tn!("ValidType");
    const CONST_FIELD: FieldName = fname!("validField");
    const CONST_VARIANT: VariantName = vname!("validVariant");
    const CONST_LIB: LibName = libname!("ValidLib");

    #[test]
    fn const_and_owned_ident_equivalence() {
        let owned = FieldName::from_str("validField").unwrap();
        assert_eq!(CONST_FIELD, owned);

        let mut set = BTreeSet::new();
        set.insert(CONST_FIELD);
        assert!(set.contains(&owned));

        encoding_roundtrip(&CONST_IDENT);
        encoding_roundtrip(&CONST_TYPE);
        encoding_roundtrip(&CONST_FIELD);
        encoding_roundtrip(&CONST_VARIANT);
        encoding_roundtrip(&CONST_LIB);

        assert_eq!(String::from(CONST_TYPE.into_ident()), "ValidType");
    }
}
