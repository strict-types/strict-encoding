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
    use alloc::boxed::Box;
    use alloc::collections::{BTreeMap, BTreeSet, VecDeque};
    use alloc::string::{String, ToString};
    use alloc::vec;
    use alloc::vec::Vec;
    use core::marker::PhantomData;
    use core::num::{NonZeroU128, NonZeroU16, NonZeroU32, NonZeroU64, NonZeroU8};

    use amplify::ascii::{
        AlphaNumUnderscore, AlphaUpper, AsciiError, AsciiString, InvalidAsciiChar,
    };
    use amplify::confined::{self, Confined, ConfinedAscii, U24MAX};
    use amplify::num::{
        i1024, i256, i512, u1, u1024, u2, u24, u256, u3, u4, u40, u48, u5, u512, u56, u6, u7,
    };
    use amplify::Bytes32;

    use super::*;
    use crate::{ConfinedIoError, DecodeError, ErrorKind, IoError, ReadRaw, WriteRaw};

    #[test]
    fn bool_and_subbyte_uint_wire_parity_and_errors() {
        encoding(&false, [0x00]);
        encoding(&true, [0x01]);

        let mut r = StrictReader::in_memory::<16>([2u8]);
        assert_eq!(bool::strict_decode(&mut r), Err(DecodeError::InvalidBool(2)));
        let mut r = StrictReader::in_memory::<16>([0xFFu8]);
        assert_eq!(bool::strict_decode(&mut r), Err(DecodeError::InvalidBool(0xFF)));

        encoding(&u1::with(0), [0]);
        encoding(&u1::with(1), [1]);
        encoding(&u2::with(3), [3]);
        encoding(&u3::with(7), [7]);
        encoding(&u4::with(15), [15]);
        encoding(&u5::with(31), [31]);
        encoding(&u6::with(63), [63]);
        encoding(&u7::with(127), [127]);

        macro_rules! assert_bad_subbyte {
            ($ty:ty, $bad:expr) => {{
                let mut r = StrictReader::in_memory::<16>([$bad]);
                assert!(matches!(
                    <$ty>::strict_decode(&mut r),
                    Err(DecodeError::EnumTagNotKnown(_, b)) if b == $bad
                ));
            }};
        }
        assert_bad_subbyte!(u1, 2);
        assert_bad_subbyte!(u2, 4);
        assert_bad_subbyte!(u3, 8);
        assert_bad_subbyte!(u4, 16);
        assert_bad_subbyte!(u5, 32);
        assert_bad_subbyte!(u6, 64);
        assert_bad_subbyte!(u7, 128);
    }

    #[test]
    fn primitives_and_nonzero_wire_parity() {
        encoding(&(), []);
        encoding(&PhantomData::<u64>, []);
        encoding(&0x42u8, [0x42]);
        encoding(&0x0102u16, [0x02, 0x01]);
        encoding(&u24::with(0x010203), [0x03, 0x02, 0x01]);
        encoding(&0x0102_0304u32, [0x04, 0x03, 0x02, 0x01]);
        encoding(&u40::with(0x0001_0203_0405_u64), [0x05, 0x04, 0x03, 0x02, 0x01]);
        encoding(&u48::with(0x0102_0304_0506u64), [0x06, 0x05, 0x04, 0x03, 0x02, 0x01]);
        encoding(&u56::with(0x0001_0203_0405_0607_u64), [0x07, 0x06, 0x05, 0x04, 0x03, 0x02, 0x01]);
        encoding_roundtrip(&u256::from(0xDEAD_BEEF_CAFE_BABEu64));
        encoding_roundtrip(&u512::from(123456789u64));
        encoding_roundtrip(&u1024::from(987654321u64));

        encoding(&(-1i8), [0xFF]);
        encoding(&(-2i16), [0xFE, 0xFF]);
        encoding(&(-3i32), [0xFD, 0xFF, 0xFF, 0xFF]);
        encoding_roundtrip(&i256::from(-42i64));
        encoding_roundtrip(&i512::from(-999i64));
        encoding_roundtrip(&i1024::from(-123456i64));

        encoding(&NonZeroU8::new(5).unwrap(), [5]);
        encoding(&NonZeroU16::new(0x0102).unwrap(), [0x02, 0x01]);
        encoding(&NonZeroU32::new(0x0102_0304).unwrap(), [0x04, 0x03, 0x02, 0x01]);
        encoding(&NonZeroU64::new(7).unwrap(), 7u64.to_le_bytes());
        encoding(&NonZeroU128::new(9).unwrap(), 9u128.to_le_bytes());

        let mut r = StrictReader::in_memory::<16>([0u8; 4]);
        assert_eq!(NonZeroU32::strict_decode(&mut r), Err(DecodeError::ZeroNatural));
    }

    #[test]
    fn option_box_and_non_copy_arrays() {
        encoding(&Option::<u16>::None, [0x00]);
        encoding(&Some(0x0102u16), [0x01, 0x02, 0x01]);
        let mut r = StrictReader::in_memory::<16>([2u8]);
        assert!(matches!(
            Option::<u16>::strict_decode(&mut r),
            Err(DecodeError::UnionTagNotKnown(_, 2))
        ));

        encoding(&Box::new(0x0102u16), [0x02, 0x01]);

        // Non-Default array elements
        let nz_arr =
            [NonZeroU16::new(1).unwrap(), NonZeroU16::new(2).unwrap(), NonZeroU16::new(3).unwrap()];
        encoding(&nz_arr, [1, 0, 2, 0, 3, 0]);

        // Non-Copy heap-allocated array elements without StrictDumb
        let non_copy_arr = [
            Confined::<Vec<u8>, 0, 8>::try_from(vec![1u8, 2]).unwrap(),
            Confined::<Vec<u8>, 0, 8>::try_from(vec![3u8]).unwrap(),
        ];
        encoding(&non_copy_arr, [2, 1, 2, 1, 3]);
    }

    #[test]
    fn truncated_hostile_len_does_not_oom() {
        // 0xFFFF_FFFF exceeds remaining() (u32::MAX - 4) and fails immediately with Confinement
        // on byte-backed types, while 0xFFFB_FFFF fits in remaining() and exercises the 64 KiB
        // chunked read_raw / prealloc cap before hitting UnexpectedEof.
        let over_remaining = [0xFFu8, 0xFF, 0xFF, 0xFF];
        let mut r = StrictReader::in_memory::<{ u32::MAX as usize }>(over_remaining);
        assert!(matches!(
            Confined::<Vec<u8>, 0, { u32::MAX as usize }>::strict_decode(&mut r),
            Err(DecodeError::Confinement(confined::Error::Oversize { .. }))
        ));

        for payload in [over_remaining, [0xFBu8, 0xFF, 0xFF, 0xFF]] {
            let mut r = StrictReader::in_memory::<{ u32::MAX as usize }>(payload);
            assert!(matches!(
                Confined::<Vec<u64>, 0, { u32::MAX as usize }>::strict_decode(&mut r),
                Err(DecodeError::Io(_))
            ));

            let mut r = StrictReader::in_memory::<{ u32::MAX as usize }>(payload);
            assert!(matches!(
                Confined::<VecDeque<u64>, 0, { u32::MAX as usize }>::strict_decode(&mut r),
                Err(DecodeError::Io(_))
            ));
        }

        let exact_remaining = [0xFBu8, 0xFF, 0xFF, 0xFF];
        let mut r = StrictReader::in_memory::<{ u32::MAX as usize }>(exact_remaining);
        assert!(matches!(
            Confined::<Vec<u8>, 0, { u32::MAX as usize }>::strict_decode(&mut r),
            Err(DecodeError::Io(_))
        ));

        let mut r = StrictReader::in_memory::<{ u32::MAX as usize }>(exact_remaining);
        assert!(matches!(
            Confined::<String, 0, { u32::MAX as usize }>::strict_decode(&mut r),
            Err(DecodeError::Io(_))
        ));

        let mut r = StrictReader::in_memory::<{ u32::MAX as usize }>(exact_remaining);
        assert!(matches!(
            Confined::<AsciiString, 0, { u32::MAX as usize }>::strict_decode(&mut r),
            Err(DecodeError::Io(_))
        ));

        let mut r = StrictReader::in_memory::<{ u32::MAX as usize }>(exact_remaining);
        assert!(matches!(
            ConfinedAscii::<0, { u32::MAX as usize }, AlphaNumUnderscore>::strict_decode(&mut r),
            Err(DecodeError::Io(_))
        ));
    }

    #[test]
    fn early_confinement_bounds_and_rstring() {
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

        // Confined<String>, Confined<AsciiString>, and RString undersize check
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
        let mut r = StrictReader::in_memory::<64>([0u8]);
        assert_eq!(
            ConfinedAscii::<1, 8, AlphaUpper, AlphaNumUnderscore>::strict_decode(&mut r),
            Err(DecodeError::Confinement(confined::Error::Undersize { len: 0, min_len: 1 }))
        );

        // Restricted ConfinedAscii valid roundtrip and invalid leading char rejection
        type IdentStr = ConfinedAscii<1, 16, AlphaUpper, AlphaNumUnderscore>;
        let ident = IdentStr::try_from_str("Valid_1").unwrap();
        encoding(&ident, [7, b'V', b'a', b'l', b'i', b'd', b'_', b'1']);

        let mut r = StrictReader::in_memory::<64>([3u8, b'1', b'a', b'b']);
        assert!(matches!(
            IdentStr::strict_decode(&mut r),
            Err(DecodeError::Ascii(AsciiError {
                pos: 0,
                cause: InvalidAsciiChar::Disallowed { .. }
            }))
        ));
    }

    #[test]
    fn bulk_bytes_and_collections_roundtrip() {
        let arr = [0xABu8; 64];
        encoding(&arr, [0xABu8; 64]);

        let bytes32 = Bytes32::from([0x5Au8; 32]);
        encoding(&bytes32, [0x5Au8; 32]);

        let vec_u8 = Confined::<Vec<u8>, 0, 512>::try_from(vec![1u8, 2, 3, 4, 5]).unwrap();
        encoding(&vec_u8, [5, 0, 1, 2, 3, 4, 5]);

        // Multi-chunk (> 64 KiB) u8 bulk encode & decode roundtrip
        let big_raw: Vec<u8> = (0..150_000usize).map(|i| (i % 251) as u8).collect();
        let big_blob = Confined::<Vec<u8>, 0, 200_000>::try_from(big_raw).unwrap();
        let w = StrictWriter::in_memory::<210_000>();
        let encoded_big = big_blob.strict_encode(w).unwrap().unbox().release();
        let mut r = StrictReader::in_memory::<210_000>(&encoded_big);
        let decoded_big = Confined::<Vec<u8>, 0, 200_000>::strict_decode(&mut r).unwrap();
        assert_eq!(decoded_big, big_blob);
        assert!(r.into_cursor().is_eof());

        let mut dq = VecDeque::new();
        dq.push_back(2u8);
        dq.push_front(1u8);
        dq.push_back(3u8);
        let dq_confined = Confined::<VecDeque<u8>, 0, 16>::try_from(dq).unwrap();
        encoding(&dq_confined, [3, 1, 2, 3]);

        let set = Confined::<BTreeSet<u16>, 0, 8>::try_from(BTreeSet::from([10u16, 20])).unwrap();
        encoding_roundtrip(&set);

        // Deterministic set & map order enforcement
        let mut r = StrictReader::in_memory::<16>([2u8, 20, 0, 10, 0]);
        assert_eq!(
            Confined::<BTreeSet<u16>, 0, 8>::strict_decode(&mut r),
            Err(DecodeError::BrokenSetOrder)
        );
        let mut r = StrictReader::in_memory::<16>([2u8, 10, 0, 10, 0]);
        assert_eq!(
            Confined::<BTreeSet<u16>, 0, 8>::strict_decode(&mut r),
            Err(DecodeError::RepeatedSetValue)
        );

        let map = Confined::<BTreeMap<u8, u16>, 0, 8>::try_from(BTreeMap::from([
            (1u8, 100u16),
            (2, 200),
        ]))
        .unwrap();
        encoding_roundtrip(&map);

        let mut r = StrictReader::in_memory::<16>([2u8, 2, 200, 0, 1, 100, 0]);
        assert_eq!(
            Confined::<BTreeMap<u8, u16>, 0, 8>::strict_decode(&mut r),
            Err(DecodeError::BrokenMapOrder)
        );
        let mut r = StrictReader::in_memory::<16>([2u8, 1, 100, 0, 1, 200, 0]);
        assert_eq!(
            Confined::<BTreeMap<u8, u16>, 0, 8>::strict_decode(&mut r),
            Err(DecodeError::RepeatedMapValue)
        );
    }

    #[test]
    fn tuples_1_to_12_roundtrip() {
        encoding(&(42u8,), [42]);
        encoding(&(NonZeroU8::new(3).unwrap(), 2u16), [3, 2, 0]);
        encoding_roundtrip(&(1u8, 2u16, 3u32, 4u64));
        encoding_roundtrip(&(1u8, 2u8, 3u8, 4u8, 5u8, 6u8, 7u8, 8u8, 9u8, 10u8, 11u8, 12u8));
    }

    #[test]
    fn ascii_decode_error_mentions_ascii() {
        let mut r = StrictReader::in_memory::<16>([1u8, 0xFF]);
        let err = Confined::<AsciiString, 0, 8>::strict_decode(&mut r).unwrap_err();
        assert!(err.to_string().contains("ASCII"), "unexpected error text: {err}");
    }

    #[test]
    fn write_raw_len_and_max_len_contracts() {
        let mut w = StrictWriter::in_memory::<1024>();
        let err = w.write_raw_len::<10>(11).unwrap_err();
        assert_eq!(
            ConfinedIoError::from_amplify_error(&err),
            Some(ConfinedIoError::Oversize { count: 11, max: 10 })
        );

        let err = w.write_raw_len::<255>(256).unwrap_err();
        assert_eq!(
            ConfinedIoError::from_amplify_error(&err),
            Some(ConfinedIoError::Oversize {
                count: 256,
                max: 255
            })
        );

        let err = w.write_raw_len::<U24MAX>(U24MAX + 1).unwrap_err();
        assert_eq!(
            ConfinedIoError::from_amplify_error(&err),
            Some(ConfinedIoError::Oversize {
                count: U24MAX + 1,
                max: U24MAX
            })
        );

        let err = w.write_raw::<4>([0u8; 5]).unwrap_err();
        assert_eq!(
            ConfinedIoError::from_amplify_error(&err),
            Some(ConfinedIoError::Oversize { count: 5, max: 4 })
        );

        let err =
            u16::strict_encode_slice::<_, 4>(&[1, 2, 3, 4, 5], StrictWriter::in_memory::<64>())
                .unwrap_err();
        assert_eq!(
            ConfinedIoError::from_amplify_error(&err),
            Some(ConfinedIoError::Oversize { count: 5, max: 4 })
        );

        let err =
            u8::strict_encode_slice::<_, 4>(&[1, 2, 3, 4, 5], StrictWriter::in_memory::<64>())
                .unwrap_err();
        assert_eq!(
            ConfinedIoError::from_amplify_error(&err),
            Some(ConfinedIoError::Oversize { count: 5, max: 4 })
        );

        let mut r = StrictReader::in_memory::<1024>([0u8; 32]);
        let err = r.read_raw::<4>(5).unwrap_err();
        assert_eq!(
            ConfinedIoError::from_amplify_error(&err),
            Some(ConfinedIoError::Oversize { count: 5, max: 4 })
        );

        let mut r = StrictReader::in_memory::<1024>([0u8; 32]);
        assert_eq!(
            u16::strict_decode_vec::<4>(&mut r, 5),
            Err(DecodeError::Confinement(confined::Error::Oversize { len: 5, max_len: 4 }))
        );
        assert_eq!(
            u8::strict_decode_vec::<4>(&mut r, 5),
            Err(DecodeError::Confinement(confined::Error::Oversize { len: 5, max_len: 4 }))
        );

        // Prefix widths across u8, u16, u24, u32 (and u64 on 64-bit)
        let mut w = StrictWriter::in_memory::<64>();
        w.write_raw_len::<255>(200).unwrap();
        w.write_raw_len::<65535>(60_000).unwrap();
        w.write_raw_len::<U24MAX>(0xAB_CDEF).unwrap();
        w.write_raw_len::<{ u32::MAX as usize }>(0x0102_0304).unwrap();
        #[cfg(target_pointer_width = "64")]
        w.write_raw_len::<{ (u32::MAX as usize) + 10 }>((u32::MAX as usize) + 5).unwrap();
        let bytes = w.unbox().release();

        let mut r = StrictReader::in_memory::<64>(&bytes);
        assert_eq!(r.read_raw_len::<255>().unwrap(), 200);
        assert_eq!(r.read_raw_len::<65535>().unwrap(), 60_000);
        assert_eq!(r.read_raw_len::<U24MAX>().unwrap(), 0xAB_CDEF);
        assert_eq!(r.read_raw_len::<{ u32::MAX as usize }>().unwrap(), 0x0102_0304);
        #[cfg(target_pointer_width = "64")]
        assert_eq!(
            r.read_raw_len::<{ (u32::MAX as usize) + 10 }>().unwrap(),
            (u32::MAX as usize) + 5
        );
        assert!(r.into_cursor().is_eof());
    }

    #[test]
    fn delegating_wrappers_forward_write_and_read_raw_len() {
        struct SpyWriter {
            buf: Vec<u8>,
            len_calls: usize,
        }
        impl WriteRaw for SpyWriter {
            fn write_raw<const MAX_LEN: usize>(
                &mut self,
                bytes: impl AsRef<[u8]>,
            ) -> Result<(), IoError> {
                self.buf.extend_from_slice(bytes.as_ref());
                Ok(())
            }
            fn write_raw_len<const MAX_LEN: usize>(&mut self, len: usize) -> Result<(), IoError> {
                self.len_calls += 1;
                self.buf.push(len as u8);
                Ok(())
            }
        }

        struct SpyReader<'a> {
            slice: &'a [u8],
            pos: usize,
            len_calls: usize,
        }
        impl ReadRaw for SpyReader<'_> {
            fn read_raw<const MAX_LEN: usize>(&mut self, len: usize) -> Result<Vec<u8>, IoError> {
                let out = self.slice[self.pos..self.pos + len].to_vec();
                self.pos += len;
                Ok(out)
            }
            fn read_raw_array<const LEN: usize>(&mut self) -> Result<[u8; LEN], IoError> {
                let mut arr = [0u8; LEN];
                arr.copy_from_slice(&self.slice[self.pos..self.pos + LEN]);
                self.pos += LEN;
                Ok(arr)
            }
            fn read_raw_len<const MAX_LEN: usize>(&mut self) -> Result<usize, DecodeError> {
                self.len_calls += 1;
                let v = self.slice[self.pos] as usize;
                self.pos += 1;
                Ok(v)
            }
        }

        type Nested = Confined<Vec<Confined<Vec<u8>, 0, 8>>, 0, 8>;
        let nested: Nested = Confined::try_from(vec![
            Confined::try_from(vec![1u8, 2]).unwrap(),
            Confined::try_from(vec![3u8]).unwrap(),
        ])
        .unwrap();

        let mut spy_w = SpyWriter {
            buf: Vec::new(),
            len_calls: 0,
        };
        nested.strict_write(&mut spy_w).unwrap();
        // 1 outer len + 2 inner lens forwarded through &mut SpyWriter, StrictWriter, and
        // CountingWriter
        assert_eq!(spy_w.len_calls, 3);

        let mut spy_r = SpyReader {
            slice: &spy_w.buf,
            pos: 0,
            len_calls: 0,
        };
        let decoded = Nested::strict_read(&mut spy_r).unwrap();
        assert_eq!(decoded, nested);
        assert_eq!(spy_r.len_calls, 3);
    }

    #[test]
    fn zero_wire_size_elements_rejected_while_wire_zst_allowed() {
        // Hostile u32::MAX count of () fails immediately on iteration 0 instead of spinning 2^32
        // times
        let mut r = StrictReader::in_memory::<8>([0xFFu8, 0xFF, 0xFF, 0xFF]);
        assert!(matches!(
            Confined::<Vec<()>, 0, { u32::MAX as usize }>::strict_decode(&mut r),
            Err(DecodeError::DataIntegrityError(_))
        ));

        let mut r = StrictReader::in_memory::<8>([0x01u8, 0x00, 0x00, 0x00]);
        assert!(matches!(
            Confined::<VecDeque<PhantomData<u8>>, 0, { u32::MAX as usize }>::strict_decode(&mut r),
            Err(DecodeError::DataIntegrityError(_))
        ));

        // Empty Vec<()> (len == 0) is valid and roundtrips as a 0-length prefix
        let empty_units = Confined::<Vec<()>, 0, 8>::new();
        encoding(&empty_units, [0x00]);

        // Non-empty Vec<()> fails on encode as well to preserve encode-decode symmetry
        let non_empty_units = Confined::<Vec<()>, 0, 8>::try_from(vec![()]).unwrap();
        let err = non_empty_units.strict_encode(StrictWriter::in_memory::<16>()).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidInput);

        // Rust ZST (size_of == 0) that DOES emit 1 wire byte per element roundtrips cleanly
        #[derive(Copy, Clone, PartialEq, Eq, Debug)]
        enum Marker {
            Only,
        }
        impl StrictEncode for Marker {
            fn strict_encode<W: WriteRaw>(&self, writer: W) -> Result<W, IoError> {
                7u8.strict_encode(writer)
            }
        }
        impl StrictDecode for Marker {
            fn strict_decode(reader: &mut impl ReadRaw) -> Result<Self, DecodeError> {
                match u8::strict_decode(reader)? {
                    7 => Ok(Self::Only),
                    other => Err(DecodeError::EnumTagNotKnown(String::from("Marker"), other)),
                }
            }
        }
        assert_eq!(core::mem::size_of::<Marker>(), 0);
        let markers =
            Confined::<Vec<Marker>, 0, 8>::try_from(vec![Marker::Only, Marker::Only]).unwrap();
        encoding(&markers, [2, 7, 7]);
    }

    #[test]
    fn large_elements_and_large_byte_arrays_roundtrip_and_reject_truncation() {
        // [[u1024; 32]; 32] is 128 KiB (> 64 KiB MAX_PREALLOC_BYTES): truncated stream fails with
        // UnexpectedEof before allocating a single 128 KiB element slot.
        type HugeElem = [[u1024; 32]; 32];
        assert_eq!(core::mem::size_of::<HugeElem>(), 128 * 1024);
        let mut r = StrictReader::in_memory::<{ u32::MAX as usize }>([0xE8u8, 0x03]);
        let err = Confined::<Vec<HugeElem>, 0, 1000>::strict_decode(&mut r).unwrap_err();
        match err {
            DecodeError::Io(io_err) => assert_eq!(io_err.kind(), ErrorKind::UnexpectedEof),
            other => panic!("expected UnexpectedEof, got {other:?}"),
        }

        // [u8; 8192] exercises the LEN > 4096 heap-chunked u8::strict_decode_array path
        let arr: Box<[u8; 8192]> = Box::new(core::array::from_fn(|i| (i % 253) as u8));
        let w = StrictWriter::in_memory::<16_384>();
        let raw = arr.strict_encode(w).unwrap().unbox().release();
        assert_eq!(raw.len(), 8192);
        let mut r = StrictReader::in_memory::<16_384>(&raw);
        let decoded = <[u8; 8192]>::strict_decode(&mut r).unwrap();
        assert_eq!(&decoded, arr.as_ref());
        assert!(r.into_cursor().is_eof());

        let mut short_r = StrictReader::in_memory::<16_384>(&raw[..100]);
        assert!(matches!(<[u8; 8192]>::strict_decode(&mut short_r), Err(DecodeError::Io(_))));
        let mut capped_r = StrictReader::in_memory::<4096>(&raw);
        assert!(matches!(
            <[u8; 8192]>::strict_decode(&mut capped_r),
            Err(DecodeError::Confinement(confined::Error::Oversize { max_len: 4096, .. }))
        ));
    }

    #[test]
    fn btreemap_validates_key_order_before_decoding_values() {
        #[derive(Clone, PartialEq, Eq, Debug)]
        struct PoisonVal(u8);
        impl StrictDecode for PoisonVal {
            fn strict_decode(reader: &mut impl ReadRaw) -> Result<Self, DecodeError> {
                match u8::strict_decode(reader)? {
                    0xFF => panic!("PoisonVal::strict_decode must not run for invalid key"),
                    b => Ok(Self(b)),
                }
            }
        }

        let mut r = StrictReader::in_memory::<16>([2u8, 2, 0xAA, 1, 0xFF]);
        assert_eq!(
            Confined::<BTreeMap<u8, PoisonVal>, 0, 8>::strict_decode(&mut r),
            Err(DecodeError::BrokenMapOrder)
        );
        // Only length (1) + first entry (2) + second key (1) = 4 bytes consumed; 0xFF untouched!
        assert_eq!(r.unbox().count(), 4);

        let mut r = StrictReader::in_memory::<16>([2u8, 1, 0xAA, 1, 0xFF]);
        assert_eq!(
            Confined::<BTreeMap<u8, PoisonVal>, 0, 8>::strict_decode(&mut r),
            Err(DecodeError::RepeatedMapValue)
        );
        assert_eq!(r.unbox().count(), 4);
    }

    #[cfg(feature = "std")]
    #[test]
    fn file_buffered_serialize_and_deserialize() {
        use crate::{DeserializeError, SerializeError, StrictDeserialize, StrictSerialize};

        #[derive(Clone, PartialEq, Eq, Debug, Default)]
        struct Blob(Confined<Vec<u8>, 0, 1024>);
        impl StrictEncode for Blob {
            fn strict_encode<W: WriteRaw>(&self, writer: W) -> Result<W, IoError> {
                self.0.strict_encode(writer)
            }
        }
        impl StrictDecode for Blob {
            fn strict_decode(reader: &mut impl ReadRaw) -> Result<Self, DecodeError> {
                Confined::strict_decode(reader).map(Self)
            }
        }
        impl StrictSerialize for Blob {}
        impl StrictDeserialize for Blob {}

        let dir = std::env::temp_dir();
        let file_name = std::format!("strict_encoding_v3_test_{}.bin", std::process::id());
        let path = dir.join(&file_name);

        let original = Blob(Confined::try_from(vec![0x11u8; 512]).unwrap());
        original.strict_serialize_to_file::<2048>(&path).unwrap();
        let loaded = Blob::strict_deserialize_from_file::<2048>(&path).unwrap();
        assert_eq!(loaded, original);

        // Failing atomic serialization (MAX = 64 < 514 bytes) leaves existing file intact and
        // cleans up temporary sibling files
        assert!(matches!(
            original.strict_serialize_to_file::<64>(&path),
            Err(SerializeError::Confinement(confined::Error::Oversize { max_len: 64, .. }))
        ));
        let still_intact = Blob::strict_deserialize_from_file::<2048>(&path).unwrap();
        assert_eq!(still_intact, original);

        let tmp_prefix = std::format!(".{file_name}.strict-tmp.{}.", std::process::id());
        for entry in std::fs::read_dir(&dir).unwrap().flatten() {
            if let Some(name) = entry.file_name().to_str() {
                assert!(
                    !name.starts_with(&tmp_prefix),
                    "leftover temp file was not cleaned up: {name}"
                );
            }
        }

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
