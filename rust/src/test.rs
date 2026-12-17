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
use core::fmt::Debug;

use crate::{StrictDecode, StrictEncode, StrictReader, StrictWriter};

pub fn encode<T: StrictEncode + Debug + Eq>(val: &T) -> Vec<u8> {
    const MAX: usize = u16::MAX as usize;

    let ast_data = StrictWriter::in_memory::<MAX>();
    val.strict_encode(ast_data).unwrap().unbox().into_confined().unwrap().release()
}

pub fn decode<T: StrictDecode + Debug + Eq>(data: impl AsRef<[u8]>) -> T {
    const MAX: usize = u16::MAX as usize;

    let mut reader = StrictReader::in_memory::<MAX>(data);
    let val2 = T::strict_decode(&mut reader).unwrap();
    let cursor = reader.into_cursor();
    assert!(cursor.is_eof(), "data not entirely consumed");

    val2
}

#[allow(dead_code)]
pub fn encoding_roundtrip<T: StrictEncode + StrictDecode + Debug + Eq>(val: &T) {
    let data = encode(val);
    let val2: T = decode(data);
    assert_eq!(val, &val2);
}

#[allow(dead_code)]
pub fn encoding<T: StrictEncode + StrictDecode + Debug + Eq>(val: &T, expect: impl AsRef<[u8]>) {
    let data = encode(val);
    assert_eq!(&data[..], expect.as_ref());
    let val2: T = decode(data);
    assert_eq!(val, &val2);
}

#[cfg(test)]
mod tests {
    use alloc::collections::{BTreeMap, BTreeSet, VecDeque};
    use alloc::string::{String, ToString};
    use alloc::vec;
    use alloc::vec::Vec;
    use core::num::{NonZeroU128, NonZeroU16, NonZeroU32, NonZeroU64, NonZeroU8};

    use amplify::ascii::AsciiString;
    use amplify::confined::{self, Confined};
    use amplify::Bytes32;

    use super::*;
    use crate::{
        DecodeError, DeserializeError, StrictDeserialize, StrictSerialize, StrictType, TypeName,
    };

    #[test]
    fn nonzero_primitive_names_and_zero_rejection() {
        assert_eq!(NonZeroU8::strict_name(), Some(tn!("N8")));
        assert_eq!(NonZeroU16::strict_name(), Some(tn!("N16")));
        assert_eq!(NonZeroU32::strict_name(), Some(tn!("N32")));
        assert_eq!(NonZeroU64::strict_name(), Some(tn!("N64")));
        assert_eq!(NonZeroU128::strict_name(), Some(tn!("N128")));

        encoding(&NonZeroU32::new(0x0102_0304).unwrap(), [0x04, 0x03, 0x02, 0x01]);
        encoding(&NonZeroU64::new(7).unwrap(), 7u64.to_le_bytes());
        encoding(&NonZeroU128::new(9).unwrap(), 9u128.to_le_bytes());

        let mut r = StrictReader::in_memory::<16>([0u8; 4]);
        assert_eq!(NonZeroU32::strict_decode(&mut r), Err(DecodeError::ZeroNatural));
    }

    #[test]
    fn truncated_large_len_does_not_oom() {
        // 4-byte length claiming u32::MAX items with 0 payload bytes must fail with
        // Io(UnexpectedEof) or Oversize, never aborting with an allocation panic.
        let payload = [0xFFu8, 0xFF, 0xFF, 0xFF];

        let mut r = StrictReader::in_memory::<{ u32::MAX as usize }>(payload);
        assert!(matches!(
            Confined::<Vec<u64>, 0, { u32::MAX as usize }>::strict_decode(&mut r),
            Err(DecodeError::Io(_))
        ));

        let mut r = StrictReader::in_memory::<{ u32::MAX as usize }>(payload);
        assert!(matches!(
            Confined::<Vec<u8>, 0, { u32::MAX as usize }>::strict_decode(&mut r),
            Err(DecodeError::Io(_))
        ));

        let mut r = StrictReader::in_memory::<{ u32::MAX as usize }>(payload);
        assert!(matches!(
            Confined::<VecDeque<u64>, 0, { u32::MAX as usize }>::strict_decode(&mut r),
            Err(DecodeError::Io(_))
        ));
    }

    #[test]
    fn early_confinement_bounds_enforcement() {
        // Oversize length prefix (5 > MAX_LEN = 4) rejected before reading elements
        let buf = [5u8, 1, 0, 2, 0, 3, 0, 4, 0, 5, 0];
        let mut r = StrictReader::in_memory::<64>(buf);
        assert_eq!(
            Confined::<Vec<u16>, 2, 4>::strict_decode(&mut r),
            Err(DecodeError::Confinement(confined::Error::Oversize { len: 5, max_len: 4 }))
        );
        // Only the 1-byte length prefix was consumed
        assert_eq!(r.unbox().count(), 1);

        // Undersize length prefix (1 < MIN_LEN = 2) rejected before reading elements
        let buf = [1u8, 42, 0];
        let mut r = StrictReader::in_memory::<64>(buf);
        assert_eq!(
            Confined::<Vec<u16>, 2, 4>::strict_decode(&mut r),
            Err(DecodeError::Confinement(confined::Error::Undersize { len: 1, min_len: 2 }))
        );
        assert_eq!(r.unbox().count(), 1);

        // Confined<String> and Confined<AsciiString> undersize check
        let mut r = StrictReader::in_memory::<64>([0u8]);
        assert_eq!(
            Confined::<String, 1, 8>::strict_decode(&mut r),
            Err(DecodeError::Confinement(confined::Error::Undersize { len: 0, min_len: 1 }))
        );
        let mut r = StrictReader::in_memory::<64>([0u8]);
        assert_eq!(
            Confined::<AsciiString, 1, 8>::strict_decode(&mut r),
            Err(DecodeError::Confinement(confined::Error::Undersize { len: 0, min_len: 1 }))
        );
    }

    #[test]
    fn bulk_bytes_and_collections_roundtrip() {
        let arr = [0xABu8; 64];
        encoding(&arr, [0xABu8; 64]);

        let bytes32 = Bytes32::from([0x5Au8; 32]);
        encoding(&bytes32, [0x5Au8; 32]);

        let vec_u8 = Confined::<Vec<u8>, 0, 512>::try_from(vec![1u8, 2, 3, 4, 5]).unwrap();
        encoding(&vec_u8, [5, 0, 1, 2, 3, 4, 5]);

        let mut dq = VecDeque::new();
        dq.push_back(2u8);
        dq.push_front(1u8);
        dq.push_back(3u8);
        let dq_confined = Confined::<VecDeque<u8>, 0, 16>::try_from(dq).unwrap();
        encoding(&dq_confined, [3, 1, 2, 3]);

        let set = Confined::<BTreeSet<u16>, 0, 8>::try_from(BTreeSet::from([10u16, 20])).unwrap();
        encoding_roundtrip(&set);

        let map = Confined::<BTreeMap<u8, u16>, 0, 8>::try_from(BTreeMap::from([
            (1u8, 100u16),
            (2, 200),
        ]))
        .unwrap();
        encoding_roundtrip(&map);
    }

    #[test]
    fn tuples_1_to_12_roundtrip() {
        encoding(&(42u8,), [42]);
        encoding_roundtrip(&(1u8, 2u16));
        encoding_roundtrip(&(1u8, 2u16, 3u32, 4u64));
        encoding_roundtrip(&(1u8, 2u8, 3u8, 4u8, 5u8, 6u8, 7u8, 8u8, 9u8, 10u8, 11u8, 12u8));
    }

    #[test]
    fn ascii_decode_error_mentions_ascii() {
        let mut r = StrictReader::in_memory::<16>([1u8, 0xFF]);
        let err = Confined::<AsciiString, 0, 8>::strict_decode(&mut r).unwrap_err();
        assert!(err.to_string().contains("ASCII"), "unexpected error text: {err}");
    }

    #[cfg(feature = "std")]
    #[test]
    fn file_buffered_serialize_and_deserialize() {
        #[derive(Clone, PartialEq, Eq, Debug, Default)]
        struct Blob(Confined<Vec<u8>, 0, 1024>);
        impl StrictType for Blob {
            const STRICT_LIB_NAME: &'static str = "TestLib";
            fn strict_name() -> Option<TypeName> { Some(tn!("Blob")) }
        }
        impl crate::StrictProduct for Blob {}
        impl crate::StrictTuple for Blob {
            const FIELD_COUNT: u8 = 1;
        }
        impl StrictEncode for Blob {
            fn strict_encode<W: crate::TypedWrite>(&self, writer: W) -> Result<W, crate::IoError> {
                writer.write_newtype::<Self>(&self.0)
            }
        }
        impl StrictDecode for Blob {
            fn strict_decode(reader: &mut impl crate::TypedRead) -> Result<Self, DecodeError> {
                use crate::ReadTuple;
                reader.read_tuple(|r| Ok(Self(r.read_field()?)))
            }
        }
        impl StrictSerialize for Blob {}
        impl StrictDeserialize for Blob {}

        let dir = std::env::temp_dir();
        let path = dir.join(std::format!("strict_encoding_v3_test_{}.bin", std::process::id()));

        let original = Blob(Confined::try_from(vec![0x11u8; 512]).unwrap());
        original.strict_serialize_to_file::<2048>(&path).unwrap();
        let loaded = Blob::strict_deserialize_from_file::<2048>(&path).unwrap();
        assert_eq!(loaded, original);

        // Append trailing byte and verify DataNotEntirelyConsumed
        {
            use std::io::Write as _;
            let mut f = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
            f.write_all(&[0x99]).unwrap();
        }
        assert_eq!(
            Blob::strict_deserialize_from_file::<2048>(&path),
            Err(DeserializeError::DataNotEntirelyConsumed)
        );

        let _ = std::fs::remove_file(&path);
    }
}
