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

use core::fmt::Debug;

use crate::{StrictDecode, StrictEncode, StrictReader, StrictWriter};

const BUF_MAX: usize = 4096;

pub fn encode_buf<T: StrictEncode>(val: &T) -> ([u8; BUF_MAX], usize) {
    let writer = StrictWriter::buffer::<BUF_MAX>();
    let confined = val.strict_encode(writer).unwrap().unbox();
    let len = confined.count();
    let buf = confined.release().into_inner();
    (buf, len)
}

pub fn decode_buf<T: StrictDecode>(data: impl AsRef<[u8]>) -> T {
    let mut reader = StrictReader::in_memory::<BUF_MAX>(data);
    let val = T::strict_decode(&mut reader).unwrap();
    let cursor = reader.into_cursor();
    assert!(cursor.is_eof(), "data not entirely consumed");
    val
}

pub fn encoding_roundtrip<T: StrictEncode + StrictDecode + Debug + Eq>(val: &T) {
    let (buf, len) = encode_buf(val);
    let val2: T = decode_buf(&buf[..len]);
    assert_eq!(val, &val2);
}

pub fn encoding<T: StrictEncode + StrictDecode + Debug + Eq>(val: &T, expect: impl AsRef<[u8]>) {
    let (buf, len) = encode_buf(val);
    assert_eq!(&buf[..len], expect.as_ref());
    let val2: T = decode_buf(&buf[..len]);
    assert_eq!(val, &val2);
}

#[cfg(test)]
mod tests {
    use core::marker::PhantomData;
    use core::num::{NonZeroU128, NonZeroU16, NonZeroU32, NonZeroU64, NonZeroU8};

    use amplify::confined::{self, U24MAX};
    use amplify::num::{
        i1024, i256, i512, u1, u1024, u2, u24, u256, u3, u4, u40, u48, u5, u512, u56, u6, u7,
    };
    use amplify::Bytes32;

    use super::*;
    use crate::amplify_io::traits::Read as AmplifyRead;
    use crate::{
        ConfinedIo, ConfinedReader, DecodeError, DeserializeError, ErrorKind, IoError, MaxLen,
        ReadRaw, SerializeError, StrictDeserialize, StrictSerialize, WriteRaw,
    };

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
    fn tuples_1_to_12_roundtrip() {
        encoding(&(42u8,), [42]);
        encoding(&(NonZeroU8::new(3).unwrap(), 2u16), [3, 2, 0]);
        encoding_roundtrip(&(1u8, 2u16, 3u32, 4u64));
        encoding_roundtrip(&(1u8, 2u8, 3u8, 4u8, 5u8, 6u8, 7u8, 8u8, 9u8, 10u8, 11u8, 12u8));
    }

    #[test]
    fn no_alloc_arrays_streams_and_whole_object_serialization() {
        encoding(&Option::<u16>::None, [0x00]);
        encoding(&Some(0x0102u16), [0x01, 0x02, 0x01]);
        let mut r = StrictReader::in_memory::<16>([2u8]);
        assert_eq!(
            Option::<u16>::strict_decode(&mut r),
            Err(DecodeError::UnionTagNotKnown("Option", 2))
        );

        let nz_arr =
            [NonZeroU16::new(1).unwrap(), NonZeroU16::new(2).unwrap(), NonZeroU16::new(3).unwrap()];
        encoding(&nz_arr, [1, 0, 2, 0, 3, 0]);

        let bytes32 = Bytes32::from([0x5Au8; 32]);
        let (b32_buf, b32_len) = encode_buf(&bytes32);
        assert_eq!(&b32_buf[..b32_len], &[0x5Au8; 32]);
        assert!(decode_buf::<Bytes32>(&b32_buf[..b32_len]) == bytes32);

        // Zero-wire-size fixed arrays fail on both encode and decode
        let err = [(); 2].strict_encode(StrictWriter::buffer::<8>()).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidInput);
        let mut r = StrictReader::in_memory::<8>([]);
        assert!(matches!(
            <[(); 2]>::strict_decode(&mut r),
            Err(DecodeError::DataIntegrityError(_))
        ));

        // ZST that emits 1 wire byte roundtrips in fixed arrays without alloc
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
                    other => Err(DecodeError::EnumTagNotKnown("Marker", other)),
                }
            }
        }
        encoding(&[Marker::Only, Marker::Only], [7, 7]);

        // Slice writer and raw prefix widths
        let mut raw_buf = [0u8; 64];
        let mut w = StrictWriter::slice::<64>(&mut raw_buf);
        w.write_raw_len::<255>(200).unwrap();
        w.write_raw_len::<65535>(60_000).unwrap();
        w.write_raw_len::<U24MAX>(0xAB_CDEF).unwrap();
        w.write_raw_len::<{ u32::MAX as usize }>(0x0102_0304).unwrap();
        #[cfg(target_pointer_width = "64")]
        w.write_raw_len::<{ (u32::MAX as usize) + 10 }>((u32::MAX as usize) + 5).unwrap();
        let written = w.unbox().count();

        let mut r = StrictReader::in_memory::<64>(&raw_buf[..written]);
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

        // Whole-object slice and amplify_io stream serialization without alloc
        #[derive(Copy, Clone, PartialEq, Eq, Debug)]
        struct Frame(u16, [u8; 3]);
        impl StrictEncode for Frame {
            fn strict_encode<W: WriteRaw>(&self, writer: W) -> Result<W, IoError> {
                let writer = self.0.strict_encode(writer)?;
                self.1.strict_encode(writer)
            }
        }
        impl StrictDecode for Frame {
            fn strict_decode(reader: &mut impl ReadRaw) -> Result<Self, DecodeError> {
                Ok(Self(u16::strict_decode(reader)?, <[u8; 3]>::strict_decode(reader)?))
            }
        }
        impl StrictSerialize for Frame {
            type MaxLen = MaxLen<8>;
        }
        impl StrictDeserialize for Frame {}

        let frame = Frame(0x0102, [10, 20, 30]);
        assert_eq!(frame.strict_serialized_len().unwrap(), 5);
        let mut out = [0u8; 8];
        let n = frame.strict_serialize_to_slice(&mut out).unwrap();
        assert_eq!(n, 5);
        assert_eq!(&out[..5], &[0x02, 0x01, 10, 20, 30]);
        assert_eq!(Frame::from_strict_serialized_slice(&out[..5]).unwrap(), frame);
        assert_eq!(Frame::strict_deserialize_io(&out[..5]).unwrap(), frame);
        assert_eq!(
            Frame::from_strict_serialized_slice(&out[..6]),
            Err(DeserializeError::DataNotEntirelyConsumed)
        );
        assert_eq!(
            Frame::from_strict_serialized_slice(&[0u8; 9]),
            Err(DeserializeError::Decode(DecodeError::Confinement(confined::Error::Oversize {
                len: 9,
                max_len: 8
            })))
        );

        // Framed / pipelined multi-message stream without requiring EOF (even in generic code)
        fn decode_two_from_stream<T: StrictDeserialize>(
            mut stream: impl AmplifyRead,
        ) -> Result<(T, T), DecodeError> {
            let first = T::strict_decode_stream_io(&mut stream)?;
            let second = T::strict_decode_stream_io(&mut stream)?;
            Ok((first, second))
        }

        let frame2 = Frame(0xABCD, [99, 88, 77]);
        let mut pipe_buf = [0u8; 16];
        let mut sink_slice = &mut pipe_buf[..];
        assert_eq!(frame.strict_serialize_io(&mut sink_slice).unwrap(), 5);
        assert_eq!(frame2.strict_serialize_io(&mut sink_slice).unwrap(), 5);
        pipe_buf[10] = 0xEE; // unconsumed trailing byte after the 2nd message
        let mut src_slice = &pipe_buf[..11];
        let (dec1, dec2) = decode_two_from_stream::<Frame>(&mut src_slice).unwrap();
        assert_eq!((dec1, dec2), (frame, frame2));
        assert_eq!(src_slice, &[0xEE]);

        // EOF probe must retry Interrupted and must NOT swallow genuine UnexpectedEof / Undersize
        struct InterruptedThenEof<'a> {
            data: &'a [u8],
            interrupted_eof: bool,
        }
        impl AmplifyRead for InterruptedThenEof<'_> {
            fn read(&mut self, buf: &mut [u8]) -> Result<usize, IoError> {
                if !self.data.is_empty() {
                    let n = buf.len().min(self.data.len());
                    buf[..n].copy_from_slice(&self.data[..n]);
                    self.data = &self.data[n..];
                    return Ok(n);
                }
                if !self.interrupted_eof {
                    self.interrupted_eof = true;
                    return Err(IoError::from_kind(ErrorKind::Interrupted));
                }
                Ok(0)
            }
        }
        let irq_reader = InterruptedThenEof {
            data: &out[..5],
            interrupted_eof: false,
        };
        assert_eq!(Frame::strict_deserialize_io(irq_reader).unwrap(), frame);

        struct UncleanEofAfterPayload<'a>(&'a [u8]);
        impl AmplifyRead for UncleanEofAfterPayload<'_> {
            fn read(&mut self, buf: &mut [u8]) -> Result<usize, IoError> {
                if !self.0.is_empty() {
                    let n = buf.len().min(self.0.len());
                    buf[..n].copy_from_slice(&self.0[..n]);
                    self.0 = &self.0[n..];
                    return Ok(n);
                }
                Err(IoError::from_kind(ErrorKind::UnexpectedEof))
            }
        }
        match Frame::strict_deserialize_io(UncleanEofAfterPayload(&out[..5])) {
            Err(DeserializeError::Decode(DecodeError::Io(err))) => {
                assert_eq!(err.kind(), ErrorKind::UnexpectedEof);
            }
            other => panic!("expected genuine UnexpectedEof error to propagate, got {other:?}"),
        }

        // Outer ConfinedReader with MIN = 6 > 5 must propagate Undersize on EOF probe
        let min6_reader = ConfinedReader::<_, 6, 8>::cursor(&out[..5]);
        assert!(matches!(
            Frame::strict_deserialize_io(min6_reader),
            Err(DeserializeError::Decode(DecodeError::Confinement(
                confined::Error::Undersize { .. }
            )))
        ));

        // Bidirectional ConfinedIo implements both WriteRaw and ReadRaw without alloc
        let mut rx_storage = [0u8; 8];
        assert_eq!(frame2.strict_serialize_io(&mut rx_storage[..]).unwrap(), 5);
        let mut tx_storage = [0u8; 8];
        let mut bidir =
            ConfinedIo::<_, 5, 8, 5, 8>::from_pair(&rx_storage[..5], &mut tx_storage[..]);
        frame.strict_write(&mut bidir).unwrap();
        let rx_frame = Frame::strict_decode(&mut bidir).unwrap();
        assert_eq!(rx_frame, frame2);
        assert_eq!(bidir.counts(), (5, 5));
        assert!(bidir.try_release().is_ok());
        assert_eq!(&tx_storage[..5], &out[..5]);

        let mut tight_bidir =
            ConfinedIo::<_, 0, 4, 0, 4>::from_pair(&rx_storage[..5], &mut tx_storage[..]);
        assert_eq!(
            frame.strict_write(&mut tight_bidir).unwrap_err().kind(),
            ErrorKind::UnexpectedEof
        );
        assert!(matches!(
            Frame::strict_decode(&mut tight_bidir),
            Err(DecodeError::Confinement(confined::Error::Oversize { .. }))
        ));

        // Tight MaxLen<4> rejects 5-byte Frame with SerializeError::Confinement
        #[derive(Copy, Clone, PartialEq, Eq, Debug)]
        struct TightFrame(Frame);
        impl StrictEncode for TightFrame {
            fn strict_encode<W: WriteRaw>(&self, writer: W) -> Result<W, IoError> {
                self.0.strict_encode(writer)
            }
        }
        impl StrictDecode for TightFrame {
            fn strict_decode(reader: &mut impl ReadRaw) -> Result<Self, DecodeError> {
                Frame::strict_decode(reader).map(Self)
            }
        }
        impl StrictSerialize for TightFrame {
            type MaxLen = MaxLen<4>;
        }
        impl StrictDeserialize for TightFrame {}

        assert!(matches!(
            TightFrame(frame).strict_serialized_len(),
            Err(SerializeError::Confinement(confined::Error::Oversize { max_len: 4, .. }))
        ));
        assert!(matches!(
            TightFrame(frame).strict_serialize_to_slice(&mut out),
            Err(SerializeError::Confinement(confined::Error::Oversize { max_len: 4, .. }))
        ));
        assert!(matches!(
            TightFrame::strict_deserialize_io(&out[..5]),
            Err(DeserializeError::Decode(DecodeError::Confinement(confined::Error::Oversize {
                max_len: 4,
                ..
            })))
        ));

        // Delegating wrappers without alloc
        struct SpyBufWriter {
            buf: [u8; 32],
            pos: usize,
            len_calls: usize,
        }
        impl WriteRaw for SpyBufWriter {
            fn write_raw<const MAX_LEN: usize>(
                &mut self,
                bytes: impl AsRef<[u8]>,
            ) -> Result<(), IoError> {
                let s = bytes.as_ref();
                self.buf[self.pos..self.pos + s.len()].copy_from_slice(s);
                self.pos += s.len();
                Ok(())
            }
            fn write_raw_len<const MAX_LEN: usize>(&mut self, len: usize) -> Result<(), IoError> {
                self.len_calls += 1;
                self.buf[self.pos] = len as u8;
                self.pos += 1;
                Ok(())
            }
        }

        struct SpyBufReader<'a> {
            slice: &'a [u8],
            pos: usize,
            len_calls: usize,
        }
        impl ReadRaw for SpyBufReader<'_> {
            fn read_raw_buf<const MAX_LEN: usize>(
                &mut self,
                buf: &mut [u8],
            ) -> Result<(), IoError> {
                buf.copy_from_slice(&self.slice[self.pos..self.pos + buf.len()]);
                self.pos += buf.len();
                Ok(())
            }
            fn read_raw_len<const MAX_LEN: usize>(&mut self) -> Result<usize, DecodeError> {
                self.len_calls += 1;
                let v = self.slice[self.pos] as usize;
                self.pos += 1;
                Ok(v)
            }
        }

        let mut spy_w = SpyBufWriter {
            buf: [0u8; 32],
            pos: 0,
            len_calls: 0,
        };
        let mut sw = StrictWriter::with(&mut spy_w);
        sw.write_raw_len::<16>(3).unwrap();
        sw.write_raw_array([1u8, 2, 3]).unwrap();
        assert_eq!(spy_w.len_calls, 1);

        let mut spy_r = SpyBufReader {
            slice: &spy_w.buf[..spy_w.pos],
            pos: 0,
            len_calls: 0,
        };
        let mut sr = StrictReader::with(&mut spy_r);
        assert_eq!(sr.read_raw_len::<16>().unwrap(), 3);
        assert_eq!(sr.read_raw_array::<3>().unwrap(), [1, 2, 3]);
        assert_eq!(spy_r.len_calls, 1);
    }
}

#[cfg(all(test, feature = "heapless"))]
mod heapless_tests {
    use amplify::confined::{self, heapless, HeaplessDeque, HeaplessString, HeaplessVec};

    use super::*;
    use crate::DecodeError;

    #[test]
    fn heapless_collections_roundtrip_and_bounds() {
        let mut hv = HeaplessVec::<u16, 8, 0, 6>::new();
        hv.push(10).unwrap();
        hv.push(20).unwrap();
        hv.push(30).unwrap();
        encoding(&hv, [3, 10, 0, 20, 0, 30, 0]);

        let mut hd = HeaplessDeque::<u8, 8, 0, 6>::new();
        hd.push_back(2).unwrap();
        hd.push_front(1).unwrap();
        hd.push_back(3).unwrap();
        encoding(&hd, [3, 1, 2, 3]);

        let mut hs_inner = heapless::String::<16>::new();
        hs_inner.push_str("strict").unwrap();
        let hs = HeaplessString::<16, 1, 12>::try_from(hs_inner).unwrap();
        encoding(&hs, [6, b's', b't', b'r', b'i', b'c', b't']);

        // Capacity exceeded when CAP < MAX_LEN and wire length exceeds CAP
        let mut r = StrictReader::in_memory::<32>([3u8, 1, 0, 2, 0, 3, 0]);
        assert_eq!(
            HeaplessVec::<u16, 2, 0, 6>::strict_decode(&mut r),
            Err(DecodeError::Confinement(confined::Error::CapacityExceeded { len: 2 }))
        );

        // Invalid UTF-8 rejected in HeaplessString
        let mut r = StrictReader::in_memory::<32>([2u8, 0xFF, 0xFE]);
        assert!(matches!(
            HeaplessString::<8, 1, 8>::strict_decode(&mut r),
            Err(DecodeError::Utf8(_))
        ));

        // Zero-wire-size elements rejected in HeaplessVec
        let mut r = StrictReader::in_memory::<32>([1u8]);
        assert!(matches!(
            HeaplessVec::<(), 4, 0, 4>::strict_decode(&mut r),
            Err(DecodeError::DataIntegrityError(_))
        ));
    }
}

#[cfg(all(test, feature = "alloc"))]
mod alloc_tests {
    use alloc::boxed::Box;
    use alloc::collections::{BTreeMap, BTreeSet, VecDeque};
    use alloc::string::{String, ToString};
    use alloc::vec;
    use alloc::vec::Vec;
    use core::marker::PhantomData;
    use core::num::NonZeroU16;

    use amplify::ascii::{
        AlphaNumUnderscore, AlphaUpper, AsciiError, AsciiString, InvalidAsciiChar,
    };
    use amplify::confined::{self, Confined, ConfinedAscii, U24MAX};
    use amplify::num::u1024;
    use amplify::Bytes32;

    use super::*;
    use crate::{ConfinedIo, ConfinedIoError, DecodeError, ErrorKind, IoError, ReadRaw, WriteRaw};

    #[test]
    fn option_box_and_non_copy_arrays() {
        encoding(&Box::new(0x0102u16), [0x02, 0x01]);

        let nz_arr =
            [NonZeroU16::new(1).unwrap(), NonZeroU16::new(2).unwrap(), NonZeroU16::new(3).unwrap()];
        encoding(&nz_arr, [1, 0, 2, 0, 3, 0]);

        // Non-Copy heap-allocated array elements without StrictDumb (stack-decoded <= 4 KiB)
        let non_copy_arr = [
            Confined::<Vec<u8>, 0, 8>::try_from(vec![1u8, 2]).unwrap(),
            Confined::<Vec<u8>, 0, 8>::try_from(vec![3u8]).unwrap(),
        ];
        encoding(&non_copy_arr, [2, 1, 2, 1, 3]);

        // Partial decode failure on non-Copy Drop elements drops already-decoded slots cleanly
        use core::sync::atomic::{AtomicUsize, Ordering};

        static DROPS: AtomicUsize = AtomicUsize::new(0);
        #[derive(PartialEq, Eq, Debug)]
        struct DropElem(u8);
        impl Drop for DropElem {
            fn drop(&mut self) { DROPS.fetch_add(usize::from(self.0 > 0), Ordering::SeqCst); }
        }
        impl StrictDecode for DropElem {
            fn strict_decode(reader: &mut impl ReadRaw) -> Result<Self, DecodeError> {
                u8::strict_decode(reader).map(Self)
            }
        }
        DROPS.store(0, Ordering::SeqCst);
        let mut short = StrictReader::in_memory::<16>([0xAAu8, 0xBB]);
        assert!(<[DropElem; 3]>::strict_decode(&mut short).is_err());
        assert_eq!(DROPS.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn truncated_hostile_len_does_not_oom() {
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
        let buf = [5u8, 1, 0, 2, 0, 3, 0, 4, 0, 5, 0];
        let mut r = StrictReader::in_memory::<64>(buf);
        assert_eq!(
            Confined::<Vec<u16>, 2, 4>::strict_decode(&mut r),
            Err(DecodeError::Confinement(confined::Error::Oversize { len: 5, max_len: 4 }))
        );
        assert_eq!(r.unbox().count(), 1);

        let buf = [1u8, 42, 0];
        let mut r = StrictReader::in_memory::<64>(buf);
        assert_eq!(
            Confined::<Vec<u16>, 2, 4>::strict_decode(&mut r),
            Err(DecodeError::Confinement(confined::Error::Undersize { len: 1, min_len: 2 }))
        );
        assert_eq!(r.unbox().count(), 1);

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

        let big_raw: Vec<u8> = (0..150_000usize).map(|i| (i % 251) as u8).collect();
        let big_blob = Confined::<Vec<u8>, 0, 200_000>::try_from(big_raw).unwrap();
        let w = StrictWriter::in_memory::<210_000>();
        let encoded_big = big_blob.strict_encode(w).unwrap().unbox().release();
        let mut r = StrictReader::in_memory::<210_000>(&encoded_big);
        let decoded_big = Confined::<Vec<u8>, 0, 200_000>::strict_decode(&mut r).unwrap();
        assert_eq!(decoded_big, big_blob);
        assert!(r.into_cursor().is_eof());

        // Bidirectional ConfinedIo chunked >64 KiB read_raw and write_raw
        let mut bidir_vec =
            ConfinedIo::<_, 0, 210_000, 0, 210_000>::from_pair(encoded_big.as_slice(), Vec::new());
        big_blob.strict_write(&mut bidir_vec).unwrap();
        let decoded_from_bidir =
            Confined::<Vec<u8>, 0, 200_000>::strict_decode(&mut bidir_vec).unwrap();
        assert_eq!(decoded_from_bidir, big_blob);
        let (_, written_vec) = bidir_vec.release().into_parts();
        assert_eq!(written_vec, encoded_big);

        let mut dq = VecDeque::new();
        dq.push_back(2u8);
        dq.push_front(1u8);
        dq.push_back(3u8);
        let dq_confined = Confined::<VecDeque<u8>, 0, 16>::try_from(dq).unwrap();
        encoding(&dq_confined, [3, 1, 2, 3]);

        let set = Confined::<BTreeSet<u16>, 0, 8>::try_from(BTreeSet::from([10u16, 20])).unwrap();
        encoding_roundtrip(&set);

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
            fn read_raw_buf<const MAX_LEN: usize>(
                &mut self,
                buf: &mut [u8],
            ) -> Result<(), IoError> {
                buf.copy_from_slice(&self.slice[self.pos..self.pos + buf.len()]);
                self.pos += buf.len();
                Ok(())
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

        let empty_units = Confined::<Vec<()>, 0, 8>::new();
        encoding(&empty_units, [0x00]);

        let non_empty_units = Confined::<Vec<()>, 0, 8>::try_from(vec![()]).unwrap();
        let err = non_empty_units.strict_encode(StrictWriter::in_memory::<16>()).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidInput);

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
                    other => Err(DecodeError::EnumTagNotKnown("Marker", other)),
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
        type HugeElem = [[u1024; 32]; 32];
        assert_eq!(core::mem::size_of::<HugeElem>(), 128 * 1024);
        let mut r = StrictReader::in_memory::<{ u32::MAX as usize }>([0xE8u8, 0x03]);
        let err = Confined::<Vec<HugeElem>, 0, 1000>::strict_decode(&mut r).unwrap_err();
        match err {
            DecodeError::Io(io_err) => assert_eq!(io_err.kind(), ErrorKind::UnexpectedEof),
            other => panic!("expected UnexpectedEof, got {other:?}"),
        }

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
        assert_eq!(r.unbox().count(), 4);

        let mut r = StrictReader::in_memory::<16>([2u8, 1, 0xAA, 1, 0xFF]);
        assert_eq!(
            Confined::<BTreeMap<u8, PoisonVal>, 0, 8>::strict_decode(&mut r),
            Err(DecodeError::RepeatedMapValue)
        );
        assert_eq!(r.unbox().count(), 4);
    }

    #[test]
    fn btreeset_and_btreemap_reject_zero_wire_elements_and_broken_ord_duplicates() {
        use core::cmp::Ordering;
        use core::sync::atomic::{AtomicUsize, Ordering as AtomicOrdering};

        // Unit `()` in BTreeSet and `((), ())` in BTreeMap must fail on non-empty encode & decode
        let unit_set = Confined::<BTreeSet<()>, 0, 8>::try_from(BTreeSet::from([()])).unwrap();
        let err = unit_set.strict_encode(StrictWriter::in_memory::<16>()).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidInput);
        let mut r = StrictReader::in_memory::<8>([1u8]);
        assert!(matches!(
            Confined::<BTreeSet<()>, 0, 8>::strict_decode(&mut r),
            Err(DecodeError::DataIntegrityError(_))
        ));

        let unit_map =
            Confined::<BTreeMap<(), ()>, 0, 8>::try_from(BTreeMap::from([((), ())])).unwrap();
        let err = unit_map.strict_encode(StrictWriter::in_memory::<16>()).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidInput);
        let mut r = StrictReader::in_memory::<8>([1u8]);
        assert!(matches!(
            Confined::<BTreeMap<(), ()>, 0, 8>::strict_decode(&mut r),
            Err(DecodeError::DataIntegrityError(_))
        ));

        // 4-byte max-u32 hostile length prefix must abort on iteration 0 without spinning
        let mut r = StrictReader::in_memory::<8>([0xFFu8, 0xFF, 0xFF, 0xFF]);
        assert!(matches!(
            Confined::<BTreeSet<()>, 0, { u32::MAX as usize }>::strict_decode(&mut r),
            Err(DecodeError::DataIntegrityError(_))
        ));
        let mut r = StrictReader::in_memory::<8>([0xFFu8, 0xFF, 0xFF, 0xFF]);
        assert!(matches!(
            Confined::<BTreeMap<(), ()>, 0, { u32::MAX as usize }>::strict_decode(&mut r),
            Err(DecodeError::DataIntegrityError(_))
        ));

        // Empty BTreeSet<()> and BTreeMap<(), ()>, as well as BTreeMap<u8, ()> (1 byte/entry), work
        encoding(&Confined::<BTreeSet<()>, 0, 8>::new(), [0x00]);
        encoding(&Confined::<BTreeMap<(), ()>, 0, 8>::new(), [0x00]);
        let u8_unit_map =
            Confined::<BTreeMap<u8, ()>, 0, 8>::try_from(BTreeMap::from([(1u8, ()), (2u8, ())]))
                .unwrap();
        encoding(&u8_unit_map, [2, 1, 2]);

        // Distinct keys decoded from 0 wire bytes must abort on iteration 0 instead of spinning
        static ZERO_DECODES: AtomicUsize = AtomicUsize::new(0);
        #[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
        struct ZeroWireKey(usize);
        impl StrictDecode for ZeroWireKey {
            fn strict_decode(_reader: &mut impl ReadRaw) -> Result<Self, DecodeError> {
                Ok(Self(ZERO_DECODES.fetch_add(1, AtomicOrdering::SeqCst)))
            }
        }

        ZERO_DECODES.store(0, AtomicOrdering::SeqCst);
        let mut r = StrictReader::in_memory::<2>([10u8, 0]);
        assert!(matches!(
            Confined::<BTreeSet<ZeroWireKey>, 0, 1000>::strict_decode(&mut r),
            Err(DecodeError::DataIntegrityError(_))
        ));
        assert_eq!(ZERO_DECODES.load(AtomicOrdering::SeqCst), 1);

        ZERO_DECODES.store(0, AtomicOrdering::SeqCst);
        let mut r = StrictReader::in_memory::<2>([10u8, 0]);
        assert!(matches!(
            Confined::<BTreeMap<ZeroWireKey, ()>, 0, 1000>::strict_decode(&mut r),
            Err(DecodeError::DataIntegrityError(_))
        ));
        assert_eq!(ZERO_DECODES.load(AtomicOrdering::SeqCst), 1);

        // Non-transitive Ord where 0 < 1, 1 < 2, but 0 == 2 must reject duplicate overwrite
        #[derive(Copy, Clone, Debug)]
        struct NonTransitiveKey(u8);
        impl PartialEq for NonTransitiveKey {
            fn eq(&self, other: &Self) -> bool { self.cmp(other) == Ordering::Equal }
        }
        impl Eq for NonTransitiveKey {}
        impl PartialOrd for NonTransitiveKey {
            fn partial_cmp(&self, other: &Self) -> Option<Ordering> { Some(self.cmp(other)) }
        }
        impl Ord for NonTransitiveKey {
            fn cmp(&self, other: &Self) -> Ordering {
                if self.0 == other.0 || (self.0.is_multiple_of(2) && other.0.is_multiple_of(2)) {
                    Ordering::Equal
                } else {
                    self.0.cmp(&other.0)
                }
            }
        }
        impl StrictDecode for NonTransitiveKey {
            fn strict_decode(reader: &mut impl ReadRaw) -> Result<Self, DecodeError> {
                u8::strict_decode(reader).map(Self)
            }
        }

        let mut r = StrictReader::in_memory::<16>([3u8, 0, 1, 2]);
        assert_eq!(
            Confined::<BTreeSet<NonTransitiveKey>, 0, 8>::strict_decode(&mut r),
            Err(DecodeError::RepeatedSetValue)
        );
        let mut r = StrictReader::in_memory::<16>([3u8, 0, 10, 1, 20, 2, 30]);
        assert_eq!(
            Confined::<BTreeMap<NonTransitiveKey, u8>, 0, 8>::strict_decode(&mut r),
            Err(DecodeError::RepeatedMapValue)
        );
    }

    #[test]
    fn impossible_isize_vec_len_and_large_truncated_probe_fail_fast() {
        struct PanicOnRead;
        impl ReadRaw for PanicOnRead {
            fn read_raw_buf<const MAX_LEN: usize>(
                &mut self,
                _buf: &mut [u8],
            ) -> Result<(), IoError> {
                panic!("must reject impossible Vec allocation before reading any element bytes");
            }
        }

        let impossible_elems = (isize::MAX as usize) / core::mem::size_of::<u1024>() + 1;
        let err = u1024::strict_decode_vec::<{ usize::MAX }>(&mut PanicOnRead, impossible_elems)
            .unwrap_err();
        match err {
            DecodeError::Io(io_err) => assert_eq!(io_err.kind(), ErrorKind::OutOfMemory),
            other => panic!("expected OutOfMemory, got {other:?}"),
        }

        let err =
            <(u1024,)>::strict_decode_vec::<{ usize::MAX }>(&mut PanicOnRead, impossible_elems)
                .unwrap_err();
        match err {
            DecodeError::Io(io_err) => assert_eq!(io_err.kind(), ErrorKind::OutOfMemory),
            other => panic!("expected OutOfMemory, got {other:?}"),
        }

        let impossible_bytes = (isize::MAX as usize) + 1;
        let io_err = PanicOnRead.read_raw::<{ usize::MAX }>(impossible_bytes).unwrap_err();
        assert_eq!(io_err.kind(), ErrorKind::OutOfMemory);

        struct ProbeTrackingReader {
            requested: usize,
        }
        impl ReadRaw for ProbeTrackingReader {
            fn read_raw_buf<const MAX_LEN: usize>(
                &mut self,
                buf: &mut [u8],
            ) -> Result<(), IoError> {
                self.requested += buf.len();
                Err(IoError::from_kind(ErrorKind::UnexpectedEof))
            }
        }

        let mut tracker = ProbeTrackingReader { requested: 0 };
        let err = tracker.read_raw::<1_000_000>(1_000_000).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::UnexpectedEof);
        assert!(
            tracker.requested <= 1024,
            "requested too many bytes before EOF: {}",
            tracker.requested
        );
    }
}
