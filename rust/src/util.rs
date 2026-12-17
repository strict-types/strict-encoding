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

use core::cmp::Ordering;
use core::fmt::{self, Display, Formatter};

use crate::{VariantName, STRICT_TYPES_LIB};

#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(Serialize, Deserialize))]
pub struct Sizing {
    pub min: u64,
    pub max: u64,
}
impl_strict_struct!(Sizing, STRICT_TYPES_LIB; min, max);

impl Sizing {
    pub const U8: Sizing = Sizing {
        min: 0,
        max: u8::MAX as u64,
    };

    pub const U16: Sizing = Sizing {
        min: 0,
        max: u16::MAX as u64,
    };

    pub const U8_NONEMPTY: Sizing = Sizing {
        min: 1,
        max: u8::MAX as u64,
    };

    pub const U16_NONEMPTY: Sizing = Sizing {
        min: 1,
        max: u16::MAX as u64,
    };

    #[inline]
    pub const fn new(min: u64, max: u64) -> Self {
        assert!(min <= max, "Sizing min must be less than or equal to max");
        Sizing { min, max }
    }

    #[inline]
    pub const fn fixed(len: u64) -> Self { Sizing { min: len, max: len } }

    #[inline]
    pub const fn is_fixed(&self) -> bool { self.min == self.max }

    #[inline]
    pub const fn check(&self, len: usize) -> bool {
        let len = len as u64;
        len >= self.min && len <= self.max
    }
}

impl Display for Sizing {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match (self.min, self.max) {
            (0, 0xFFFF) => Ok(()),
            (min, max) if min == max => write!(f, " ^ {min}"),
            (0, max) => write!(f, " ^ ..{max:#x}"),
            (min, 0xFFFF) => write!(f, " ^ {min}.."),
            (min, max) => write!(f, " ^ {min}..{max:#x}"),
        }
    }
}

#[derive(Clone, Eq, PartialEq, Hash, Debug)]
pub struct Variant {
    pub name: VariantName,
    pub tag: u8,
}
impl_strict_struct!(Variant, STRICT_TYPES_LIB; name, tag);

#[cfg(feature = "serde")]
// The manual serde implementation is needed due to `Variant` being used as a key in maps (like enum
// or union fields), and serde text implementations such as JSON can't serialize map keys if they
// are not strings. This solves the issue, by putting string serialization of `Variant` for
// human-readable serializers
mod _serde {
    use alloc::format;
    use alloc::string::String;
    use core::str::FromStr;

    use serde::ser::SerializeStruct;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use super::*;

    impl Serialize for Variant {
        fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
        where S: Serializer {
            if serializer.is_human_readable() {
                serializer.serialize_str(&format!("{}:{}", self.name, self.tag))
            } else {
                let mut s = serializer.serialize_struct("Variant", 2)?;
                s.serialize_field("name", &self.name)?;
                s.serialize_field("tag", &self.tag)?;
                s.end()
            }
        }
    }

    impl<'de> Deserialize<'de> for Variant {
        fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
        where D: Deserializer<'de> {
            if deserializer.is_human_readable() {
                let s = String::deserialize(deserializer)?;
                let mut split = s.split(':');
                let (name, tag) = (split.next(), split.next());
                if split.next().is_some() {
                    return Err(serde::de::Error::custom(format!(
                        "Invalid variant format: '{}'. Expected 'name:tag'",
                        s
                    )));
                }
                match (name, tag) {
                    (Some(name), Some(tag)) => {
                        let name = VariantName::from_str(name).map_err(|e| {
                            serde::de::Error::custom(format!("Invalid variant name: {}", e))
                        })?;
                        let tag = tag.parse::<u8>().map_err(|e| {
                            serde::de::Error::custom(format!("Invalid variant tag: {}", e))
                        })?;
                        Ok(Variant { name, tag })
                    }
                    _ => Err(serde::de::Error::custom(format!(
                        "Invalid variant format: '{}'. Expected 'name:tag'",
                        s
                    ))),
                }
            } else {
                #[cfg_attr(feature = "serde", derive(Deserialize), serde(rename = "Variant"))]
                struct VariantFields {
                    name: VariantName,
                    tag: u8,
                }
                let VariantFields { name, tag } = VariantFields::deserialize(deserializer)?;
                Ok(Variant { name, tag })
            }
        }
    }
}

impl Variant {
    #[inline]
    pub const fn named(tag: u8, name: VariantName) -> Variant { Variant { name, tag } }

    #[inline]
    pub const fn none() -> Variant {
        Variant {
            name: VariantName::from_static("none"),
            tag: 0,
        }
    }

    #[inline]
    pub const fn some() -> Variant {
        Variant {
            name: VariantName::from_static("some"),
            tag: 1,
        }
    }
}

impl PartialOrd for Variant {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> { Some(self.cmp(other)) }
}

impl Ord for Variant {
    #[inline]
    fn cmp(&self, other: &Self) -> Ordering {
        (self.tag, &self.name).cmp(&(other.tag, &other.name))
    }
}

impl Display for Variant {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.name)?;
        Ok(())
    }
}

#[cfg(test)]
mod test {
    #![allow(unused)]

    use alloc::collections::BTreeMap;
    use alloc::vec::Vec;

    use crate::*;

    #[test]
    fn variant_eq_ord_invariants() {
        let a0 = Variant::named(0, vname!("a"));
        let b0 = Variant::named(0, vname!("b"));
        let b1 = Variant::named(1, vname!("b"));

        assert_ne!(a0, b0);
        assert_ne!(b0, b1);
        assert_ne!(a0, b1);
        assert!(a0 < b0);
        assert!(b0 < b1);
        assert!(a0 < b1);

        let mut map = BTreeMap::new();
        map.insert(a0.clone(), 1);
        map.insert(b0.clone(), 2);
        map.insert(b1.clone(), 3);
        assert_eq!(map.len(), 3);
        assert_eq!(map.get(&a0), Some(&1));
        assert_eq!(map.get(&b0), Some(&2));
        assert_eq!(map.get(&b1), Some(&3));
    }

    #[test]
    #[should_panic(expected = "Sizing min must be less than or equal to max")]
    fn sizing_invalid_bounds_panics() { let _ = Sizing::new(10, 5); }

    #[cfg(feature = "serde")]
    #[test]
    fn variant_serde_roundtrip() {
        let variant_orig = Variant::strict_dumb();

        // CBOR
        let mut buf = Vec::new();
        ciborium::into_writer(&variant_orig, &mut buf).unwrap();
        let variant_post: Variant = ciborium::from_reader(&buf[..]).unwrap();
        assert_eq!(variant_orig, variant_post);

        // JSON
        let variant_str = serde_json::to_string(&variant_orig).unwrap();
        let variant_post: Variant = serde_json::from_str(&variant_str).unwrap();
        assert_eq!(variant_orig, variant_post);

        // YAML
        let variant_str = serde_yaml::to_string(&variant_orig).unwrap();
        let variant_post: Variant = serde_yaml::from_str(&variant_str).unwrap();
        assert_eq!(variant_orig, variant_post);
    }
}
