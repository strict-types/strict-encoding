// Strict encoding library for deterministic binary serialization.
//
// SPDX-License-Identifier: Apache-2.0

#![no_std]
#![forbid(unsafe_code)]
#![deny(unused_imports, dead_code, warnings)]

#[cfg(feature = "alloc")]
extern crate alloc;

use core::error::Error as CoreError;
use core::num::NonZeroU16;

use amplify::ascii::{AsciiError, InvalidAsciiChar};
use amplify::num::{i256, u256};
use amplify::{confined, Bytes32};
use strict_encoding::{
    ConfinedIoError, DecodeError, DeserializeError, ErrorKind, IoError, SerializeError,
    StrictDecode, StrictEncode, StrictReader, StrictWriter,
};

fn assert_core_error<E: CoreError>() {}

#[test]
fn errors_implement_core_error() {
    assert_core_error::<IoError>();
    assert_core_error::<ConfinedIoError>();
    assert_core_error::<DecodeError>();
    assert_core_error::<SerializeError>();
    assert_core_error::<DeserializeError>();
    assert_core_error::<AsciiError>();
    assert_core_error::<InvalidAsciiChar>();
    #[cfg(feature = "alloc")]
    assert_core_error::<strict_encoding::ConfinedAsciiError>();
}

#[test]
fn no_std_no_alloc_streams_counters_and_limits() {
    let nz = [NonZeroU16::new(10).unwrap(), NonZeroU16::new(20).unwrap()];
    let b32 = Bytes32::from([0xCCu8; 32]);
    let big = i256::from(-42i64);
    let tuple = (nz, b32, big, Some(0x7Fu8));

    let sink = StrictWriter::sink::<128>();
    let _ = tuple.strict_encode(sink).unwrap();

    let counter = StrictWriter::counter::<128>();
    let counted_len = tuple.strict_encode(counter).unwrap().unbox().count();
    assert_eq!(counted_len, 4 + 32 + 32 + 2);

    let buf_writer = StrictWriter::buffer::<128>();
    let cw = tuple.strict_encode(buf_writer).unwrap().unbox();
    assert_eq!(cw.count(), counted_len);
    let raw_arr = cw.release().into_inner();
    let encoded = &raw_arr[..counted_len];

    let mut slice_buf = [0u8; 128];
    let slice_writer = StrictWriter::slice::<128>(&mut slice_buf);
    let slice_cw = tuple.strict_encode(slice_writer).unwrap().unbox();
    assert_eq!(slice_cw.count(), counted_len);
    assert_eq!(&slice_buf[..counted_len], encoded);

    // Oversize enforcement on sink, counter, and reader without alloc
    assert_eq!(
        tuple.strict_encode(StrictWriter::sink::<8>()).unwrap_err().kind(),
        ErrorKind::UnexpectedEof
    );
    assert_eq!(
        tuple.strict_encode(StrictWriter::counter::<8>()).unwrap_err().kind(),
        ErrorKind::UnexpectedEof
    );

    let mut small_r = StrictReader::in_memory::<8>(encoded);
    assert!(matches!(
        <([NonZeroU16; 2], Bytes32)>::strict_decode(&mut small_r),
        Err(DecodeError::Confinement(confined::Error::Oversize { .. }))
    ));

    let mut r = StrictReader::in_memory::<128>(encoded);
    let (dec_nz, dec_b32, dec_big, dec_opt) =
        <([NonZeroU16; 2], Bytes32, i256, Option<u8>)>::strict_decode(&mut r).unwrap();
    assert_eq!(dec_nz, nz);
    assert!(dec_b32 == b32);
    assert_eq!(dec_big, big);
    assert_eq!(dec_opt, Some(0x7F));
    assert!(r.into_cursor().is_eof());

    // Stream reader/writer over slices without alloc
    let mut stream_out = [0u8; 128];
    let sw = StrictWriter::stream::<128>(&mut stream_out[..]);
    let written = tuple.strict_encode(sw).unwrap().unbox().count();
    assert_eq!(written, counted_len);
    let mut sr = StrictReader::stream::<128>(&stream_out[..written]);
    let (_, dec_b32_stream, _, _) =
        <([NonZeroU16; 2], Bytes32, i256, Option<u8>)>::strict_decode(&mut sr).unwrap();
    assert!(dec_b32_stream == b32);

    // Underlying slice WriteZero surfaces as IoError
    let mut tiny_slice = [0u8; 2];
    let err = tuple.strict_encode(StrictWriter::stream::<128>(&mut tiny_slice[..])).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::WriteZero);

    let mut counter_reader = StrictReader::counter::<256>();
    let _ = u256::strict_decode(&mut counter_reader).unwrap();
    let confined_counter = counter_reader.unbox();
    assert_eq!(confined_counter.count(), 32);
    assert_eq!(confined_counter.release().count(), 32);
}

#[cfg(feature = "derive")]
mod derived_no_alloc {
    use amplify::confined;
    use amplify::num::{i256, u1, u24, u256};
    use strict_encoding::{
        DecodeError, DeserializeError, ErrorKind, SerializeError, StrictDecode, StrictDeserialize,
        StrictEncode, StrictReader, StrictSerialize, StrictWriter,
    };

    #[derive(Copy, Clone, PartialEq, Eq, Debug)]
    #[derive(StrictEncode, StrictDecode)]
    #[strict_type(lib = "NoAllocLib", tags = repr, into_u8, try_from_u8)]
    #[repr(u8)]
    enum NoAllocMode {
        #[strict_type(dumb)]
        Alpha = 1,
        Beta = 2,
    }

    #[derive(Copy, Clone, PartialEq, Eq, Debug)]
    #[derive(StrictEncode, StrictDecode)]
    #[strict_type(lib = "NoAllocLib", tags = custom)]
    enum NoAllocPayload {
        #[strict_type(tag = 0x10)]
        Empty,
        #[strict_type(tag = 0x20)]
        Tuple(u24, #[strict_type(skip)] u16, u256),
        #[strict_type(tag = 0x30, dumb)]
        Named {
            code: u16,
            digest: [u8; 32],
            #[strict_type(skip)]
            transient: [u8; 4],
        },
    }

    #[derive(Copy, Clone, PartialEq, Eq, Debug)]
    #[derive(StrictEncode, StrictDecode, StrictSerialize, StrictDeserialize)]
    #[strict_type(lib = "NoAllocLib", rename = "NoAllocPacket", max_len = 128)]
    struct NoAllocPacket {
        mode: NoAllocMode,
        signed_big: i256,
        items: [u16; 3],
        payload: NoAllocPayload,
    }

    #[derive(Copy, Clone, PartialEq, Eq, Debug)]
    #[derive(StrictEncode, StrictDecode, StrictSerialize, StrictDeserialize)]
    #[strict_encoding(max_len = 4)]
    struct NoAllocTight([u8; 5]);

    #[derive(Copy, Clone, PartialEq, Eq, Debug)]
    #[derive(StrictEncode, StrictDecode)]
    struct BinaryFrame(bool, u1, [u8; 4]);

    #[test]
    fn no_alloc_derive_roundtrip_and_limits() {
        let frame = BinaryFrame(true, u1::with(1), [0xDE, 0xAD, 0xBE, 0xEF]);
        let fw = frame.strict_encode(StrictWriter::buffer::<16>()).unwrap().unbox();
        let flen = fw.count();
        let fbuf = fw.release().into_inner();
        assert_eq!(&fbuf[..flen], &[1, 1, 0xDE, 0xAD, 0xBE, 0xEF]);
        let mut fr = StrictReader::in_memory::<16>(&fbuf[..flen]);
        assert_eq!(BinaryFrame::strict_decode(&mut fr).unwrap(), frame);
        assert!(fr.into_cursor().is_eof());

        let mut bad_mode = StrictReader::in_memory::<8>([0x99u8]);
        assert_eq!(
            NoAllocMode::strict_decode(&mut bad_mode),
            Err(DecodeError::EnumTagNotKnown("NoAllocMode", 0x99))
        );
        let mut bad_payload = StrictReader::in_memory::<8>([0x99u8]);
        assert_eq!(
            NoAllocPayload::strict_decode(&mut bad_payload),
            Err(DecodeError::UnionTagNotKnown("NoAllocPayload", 0x99))
        );

        let pkt = NoAllocPacket {
            mode: NoAllocMode::Beta,
            signed_big: i256::from(-42i64),
            items: [10, 20, 30],
            payload: NoAllocPayload::Named {
                code: 0x1234,
                digest: [0xABu8; 32],
                transient: [1, 2, 3, 4],
            },
        };
        let expected_len = pkt.strict_serialized_len().unwrap();
        let mut raw = [0u8; 128];
        let written = pkt.strict_serialize_to_slice(&mut raw).unwrap();
        assert_eq!(written, expected_len);

        let decoded = NoAllocPacket::from_strict_serialized_slice(&raw[..written]).unwrap();
        assert_eq!(decoded.payload, NoAllocPayload::Named {
            code: 0x1234,
            digest: [0xABu8; 32],
            transient: [0; 4],
        });
        assert_eq!(NoAllocPacket::strict_deserialize_io(&raw[..written]).unwrap(), decoded);

        // Multi-packet continuous stream without alloc
        let pkt2 = NoAllocPacket {
            mode: NoAllocMode::Alpha,
            signed_big: i256::from(99i64),
            items: [1, 2, 3],
            payload: NoAllocPayload::Empty,
        };
        let mut stream_buf = [0u8; 256];
        let mut write_cursor = &mut stream_buf[..];
        let n1 = pkt.strict_serialize_io(&mut write_cursor).unwrap();
        let n2 = pkt2.strict_serialize_io(&mut write_cursor).unwrap();
        let mut read_cursor = &stream_buf[..n1 + n2];
        assert_eq!(NoAllocPacket::strict_decode_stream_io(&mut read_cursor).unwrap(), decoded);
        assert_eq!(NoAllocPacket::strict_decode_stream_io(&mut read_cursor).unwrap(), pkt2);
        assert!(read_cursor.is_empty());

        // Confinement Oversize without alloc
        let tight = NoAllocTight([1, 2, 3, 4, 5]);
        assert_eq!(
            tight.strict_serialized_len(),
            Err(SerializeError::Confinement(confined::Error::Oversize { len: 5, max_len: 4 }))
        );
        assert_eq!(
            tight.strict_serialize_to_slice(&mut raw),
            Err(SerializeError::Confinement(confined::Error::Oversize { len: 5, max_len: 4 }))
        );

        // Inner field `max_len = 0` or `max_len = 3` inside outer `MaxLen<128>` must preserve
        // exact inner bounds rather than being rewritten to `max_len: 128` in `no_alloc`
        #[derive(Copy, Clone, PartialEq, Eq, Debug)]
        struct InnerBoundedField(usize);
        impl StrictEncode for InnerBoundedField {
            fn strict_encode<W: strict_encoding::WriteRaw>(
                &self,
                mut writer: W,
            ) -> Result<W, strict_encoding::IoError> {
                writer.write_raw_len::<3>(self.0)?;
                Ok(writer)
            }
        }
        impl StrictDecode for InnerBoundedField {
            fn strict_decode(
                reader: &mut impl strict_encoding::ReadRaw,
            ) -> Result<Self, DecodeError> {
                reader.read_raw_len::<0>().map(Self)
            }
        }
        impl StrictSerialize for InnerBoundedField {
            type MaxLen = strict_encoding::MaxLen<128>;
        }
        impl StrictDeserialize for InnerBoundedField {}

        assert_eq!(
            InnerBoundedField(5).strict_serialized_len(),
            Err(SerializeError::Confinement(confined::Error::Oversize { len: 5, max_len: 3 }))
        );
        assert_eq!(
            InnerBoundedField(5).strict_serialize_to_slice(&mut raw),
            Err(SerializeError::Confinement(confined::Error::Oversize { len: 5, max_len: 3 }))
        );
        assert_eq!(
            InnerBoundedField::from_strict_serialized_slice(&[0x01]),
            Err(DeserializeError::Decode(DecodeError::Confinement(confined::Error::Oversize {
                len: 1,
                max_len: 0
            })))
        );
        assert_eq!(
            InnerBoundedField::strict_decode_stream_io(&[0x01u8][..]),
            Err(DecodeError::Confinement(confined::Error::Oversize { len: 1, max_len: 0 }))
        );
        assert!(matches!(
            NoAllocPacket::from_strict_serialized_slice(&[0u8; 129]),
            Err(DeserializeError::Decode(DecodeError::Confinement(confined::Error::Oversize {
                len: 129,
                max_len: 128
            })))
        ));

        // Unexpected EOF and trailing byte detection without alloc
        match NoAllocPacket::from_strict_serialized_slice(&raw[..3]) {
            Err(DeserializeError::Decode(DecodeError::Io(err))) => {
                assert_eq!(err.kind(), ErrorKind::UnexpectedEof);
            }
            other => panic!("expected UnexpectedEof, got {other:?}"),
        }
        assert_eq!(
            NoAllocPacket::from_strict_serialized_slice(&raw[..written + 1]),
            Err(DeserializeError::DataNotEntirelyConsumed)
        );
    }
}

#[cfg(feature = "heapless")]
mod heapless_no_alloc {
    use amplify::confined::{heapless, HeaplessDeque, HeaplessString, HeaplessVec};
    use strict_encoding::{StrictDecode, StrictEncode, StrictReader, StrictWriter};

    #[test]
    fn no_std_heapless_roundtrip() {
        let mut vec = HeaplessVec::<u16, 8, 0, 8>::new();
        vec.push(0x0102).unwrap();
        vec.push(0x0304).unwrap();

        let mut dq = HeaplessDeque::<u8, 8, 0, 8>::new();
        dq.push_back(20).unwrap();
        dq.push_front(10).unwrap();

        let mut s_raw = heapless::String::<16>::new();
        s_raw.push_str("embedded").unwrap();
        let text = HeaplessString::<16, 1, 16>::try_from(s_raw).unwrap();

        let bundle = (vec, dq, text);
        let cw = bundle.strict_encode(StrictWriter::buffer::<64>()).unwrap().unbox();
        let len = cw.count();
        let buf = cw.release().into_inner();

        let mut r = StrictReader::in_memory::<64>(&buf[..len]);
        let decoded = <(
            HeaplessVec<u16, 8, 0, 8>,
            HeaplessDeque<u8, 8, 0, 8>,
            HeaplessString<16, 1, 16>,
        )>::strict_decode(&mut r)
        .unwrap();
        assert_eq!(decoded, bundle);
        assert!(r.into_cursor().is_eof());
    }
}

#[cfg(feature = "alloc")]
mod alloc_suite {
    use alloc::collections::{BTreeMap, BTreeSet, VecDeque};
    use alloc::string::String;
    use alloc::vec;
    use alloc::vec::Vec;

    use amplify::ascii::{AlphaNumUnderscore, AsciiError, InvalidAsciiChar};
    use amplify::confined::{self, Confined, ConfinedAscii, ConfinedAsciiError};
    use amplify::num::u256;
    use strict_encoding::{
        ConfinedIoError, DecodeError, StrictDecode, StrictEncode, StrictReader, StrictWriter,
    };

    #[test]
    fn no_std_core_rstring_confined_and_limits() {
        type Label = ConfinedAscii<1, 16, AlphaNumUnderscore>;

        let label = Label::try_from_str("node_01").unwrap();
        let writer = StrictWriter::in_memory::<32>();
        let raw_label = label.strict_encode(writer).unwrap().unbox().release();
        assert_eq!(raw_label, b"\x07node_01");
        let mut reader = StrictReader::in_memory::<32>(&raw_label);
        assert_eq!(Label::strict_decode(&mut reader).unwrap(), label);
        assert!(reader.into_cursor().is_eof());

        assert!(matches!(
            "bad-hyphen".parse::<Label>(),
            Err(ConfinedAsciiError::Ascii(AsciiError {
                pos: 3,
                cause: InvalidAsciiChar::Disallowed { .. }
            }))
        ));
        let mut bad_r = StrictReader::in_memory::<32>([3u8, b'a', b'-', b'b']);
        assert!(matches!(
            Label::strict_decode(&mut bad_r),
            Err(DecodeError::Ascii(AsciiError {
                pos: 1,
                cause: InvalidAsciiChar::Disallowed { .. }
            }))
        ));
        let mut empty_r = StrictReader::in_memory::<32>([0u8]);
        assert_eq!(
            Label::strict_decode(&mut empty_r),
            Err(DecodeError::Confinement(confined::Error::Undersize { len: 0, min_len: 1 }))
        );

        let vec_items = Confined::<Vec<u16>, 0, 8>::try_from(vec![10u16, 20, 30]).unwrap();
        let mut dq = VecDeque::new();
        dq.push_back(2u8);
        dq.push_front(1u8);
        let dq_items = Confined::<VecDeque<u8>, 0, 8>::try_from(dq).unwrap();
        let set_items =
            Confined::<BTreeSet<u16>, 0, 8>::try_from(BTreeSet::from([1u16, 5])).unwrap();
        let map_items = Confined::<BTreeMap<u8, u16>, 0, 8>::try_from(BTreeMap::from([
            (1u8, 100u16),
            (2, 200),
        ]))
        .unwrap();
        let text = Confined::<String, 0, 16>::try_from(String::from("hello")).unwrap();

        let tuple = (&vec_items, &dq_items, &set_items, &map_items, &text);

        let sink = StrictWriter::sink::<64>();
        let _ = tuple.strict_encode(sink).unwrap();

        let counter = StrictWriter::counter::<64>();
        let counted_len = tuple.strict_encode(counter).unwrap().unbox().count();

        let encoded =
            tuple.strict_encode(StrictWriter::in_memory::<64>()).unwrap().unbox().release();
        assert_eq!(encoded.len(), counted_len);

        let sink_oversize = tuple.strict_encode(StrictWriter::sink::<4>()).unwrap_err();
        assert!(matches!(
            ConfinedIoError::from_amplify_error(&sink_oversize),
            Some(ConfinedIoError::Oversize { max: 4, .. })
        ));
        let counter_oversize = tuple.strict_encode(StrictWriter::counter::<4>()).unwrap_err();
        assert!(matches!(
            ConfinedIoError::from_amplify_error(&counter_oversize),
            Some(ConfinedIoError::Oversize { max: 4, .. })
        ));

        type VecU16 = Confined<Vec<u16>, 0, 8>;
        type DequeU8 = Confined<VecDeque<u8>, 0, 8>;
        type SetU16 = Confined<BTreeSet<u16>, 0, 8>;
        type MapU8U16 = Confined<BTreeMap<u8, u16>, 0, 8>;
        type ShortStr = Confined<String, 0, 16>;
        type CollectionsBundle = (VecU16, DequeU8, SetU16, MapU8U16, ShortStr);

        let mut r = StrictReader::in_memory::<64>(&encoded);
        let decoded = CollectionsBundle::strict_decode(&mut r).unwrap();
        assert_eq!(decoded, (vec_items, dq_items, set_items, map_items, text));
        assert!(r.into_cursor().is_eof());

        let mut small_r = StrictReader::in_memory::<4>(&encoded);
        let read_err = <(Confined<Vec<u16>, 0, 8>,)>::strict_decode(&mut small_r).unwrap_err();
        assert!(matches!(
            read_err,
            DecodeError::Confinement(confined::Error::Oversize { max_len: 4, .. })
        ));

        let mut counter_reader = StrictReader::counter::<256>();
        let _ = u256::strict_decode(&mut counter_reader).unwrap();
        let confined_counter = counter_reader.unbox();
        assert_eq!(confined_counter.count(), 32);
        assert_eq!(confined_counter.release().count(), 32);
    }
}

#[cfg(all(feature = "derive", feature = "alloc"))]
mod derived {
    use alloc::collections::VecDeque;
    use alloc::vec;
    use alloc::vec::Vec;

    use amplify::ascii::{AlphaNumUnderscore, AlphaUpper};
    use amplify::confined::{self, Confined, ConfinedAscii};
    use amplify::num::{i256, u1, u24, u256};
    use amplify::Bytes32;
    use strict_encoding::amplify_io::CursorDeque;
    use strict_encoding::{
        ConfinedIoError, DecodeError, DeserializeError, ErrorKind, SerializeError, StrictDecode,
        StrictDeserialize, StrictEncode, StrictReader, StrictSerialize, StrictWriter,
    };

    #[derive(Copy, Clone, PartialEq, Eq, Debug)]
    #[derive(StrictEncode, StrictDecode)]
    #[strict_type(lib = "NoStdTestLib", tags = repr, into_u8, try_from_u8)]
    #[repr(u8)]
    enum Mode {
        #[strict_type(dumb)]
        Alpha = 1,
        Beta = 2,
    }

    #[derive(Clone, PartialEq, Eq, Debug)]
    #[derive(StrictEncode, StrictDecode)]
    #[strict_type(lib = "NoStdTestLib", tags = custom)]
    enum Payload {
        #[strict_type(tag = 0x10)]
        Empty,
        #[strict_type(tag = 0x20)]
        Tuple(u24, #[strict_type(skip)] u16, u256),
        #[strict_type(tag = 0x30, dumb)]
        Named {
            #[strict_type(dumb = ConfinedAscii::try_from_str("Default_Id").unwrap())]
            r#type: ConfinedAscii<1, 16, AlphaUpper, AlphaNumUnderscore>,
            hash: Bytes32,
            #[strict_type(skip)]
            transient: Vec<u8>,
        },
    }

    #[derive(Clone, PartialEq, Eq, Debug)]
    #[derive(StrictEncode, StrictDecode, StrictSerialize, StrictDeserialize)]
    #[strict_type(lib = "NoStdTestLib", rename = "Packet", max_len = 256)]
    struct NoStdPacket {
        mode: Mode,
        signed_big: i256,
        label: ConfinedAscii<1, 16, AlphaNumUnderscore>,
        items: Confined<Vec<u16>, 0, 8>,
        payload: Payload,
    }

    #[derive(Clone, PartialEq, Eq, Debug)]
    #[derive(StrictEncode, StrictDecode, StrictSerialize, StrictDeserialize)]
    #[strict_encoding(max_len = 4)]
    struct TightPacket(Confined<Vec<u8>, 0, 16>);

    #[derive(Clone, PartialEq, Eq, Debug)]
    #[derive(StrictEncode, StrictDecode)]
    struct BinaryFrame(bool, u1, [u8; 4]);

    #[test]
    fn no_std_roundtrip_and_limits() {
        let frame = BinaryFrame(true, u1::with(1), [0xDE, 0xAD, 0xBE, 0xEF]);
        let frame_raw =
            frame.strict_encode(StrictWriter::in_memory::<16>()).unwrap().unbox().release();
        assert_eq!(frame_raw, [1, 1, 0xDE, 0xAD, 0xBE, 0xEF]);
        let mut frame_r = StrictReader::in_memory::<16>(&frame_raw);
        assert_eq!(BinaryFrame::strict_decode(&mut frame_r).unwrap(), frame);
        assert!(frame_r.into_cursor().is_eof());

        let mut bad_mode = StrictReader::in_memory::<8>([0x99u8]);
        assert!(matches!(
            Mode::strict_decode(&mut bad_mode),
            Err(DecodeError::EnumTagNotKnown(_, 0x99))
        ));
        let mut bad_payload = StrictReader::in_memory::<8>([0x99u8]);
        assert!(matches!(
            Payload::strict_decode(&mut bad_payload),
            Err(DecodeError::UnionTagNotKnown(_, 0x99))
        ));

        let named_packet = NoStdPacket {
            mode: Mode::Alpha,
            signed_big: i256::from(0i64),
            label: ConfinedAscii::try_from_str("named_pkt").unwrap(),
            items: Confined::new(),
            payload: Payload::Named {
                r#type: ConfinedAscii::try_from_str("Asset_Type").unwrap(),
                hash: Bytes32::from([0xABu8; 32]),
                transient: vec![1, 2, 3],
            },
        };
        let named_bytes = named_packet.to_strict_serialized().unwrap();
        let named_len = named_packet.strict_serialized_len().unwrap();
        assert_eq!(named_bytes.len(), named_len);
        let named_decoded = NoStdPacket::from_strict_serialized(named_bytes).unwrap();
        assert_eq!(named_decoded.payload, Payload::Named {
            r#type: ConfinedAscii::try_from_str("Asset_Type").unwrap(),
            hash: Bytes32::from([0xABu8; 32]),
            transient: Vec::new(),
        });

        let packet = NoStdPacket {
            mode: Mode::Beta,
            signed_big: i256::from(-42i64),
            label: ConfinedAscii::try_from_str("node_01").unwrap(),
            items: Confined::try_from(vec![10u16, 20, 30]).unwrap(),
            payload: Payload::Tuple(u24::with(0x123456), 999, u256::from(0xdeadbeef_u64)),
        };

        let sink = StrictWriter::sink::<256>();
        let _ = packet.strict_encode(sink).unwrap();

        let counter = StrictWriter::counter::<256>();
        let counted_len = packet.strict_encode(counter).unwrap().unbox().count();
        let expected_len = packet.strict_serialized_len().unwrap();
        let serialized = packet.to_strict_serialized().unwrap();
        assert_eq!(counted_len, expected_len);
        assert_eq!(serialized.len(), expected_len);

        let decoded = NoStdPacket::from_strict_serialized(serialized.clone()).unwrap();
        assert_eq!(
            decoded.payload,
            Payload::Tuple(u24::with(0x123456), 0, u256::from(0xdeadbeef_u64))
        );

        let oversize_tight = TightPacket(Confined::try_from(vec![1u8, 2, 3, 4]).unwrap());
        assert!(matches!(
            oversize_tight.to_strict_serialized(),
            Err(SerializeError::Confinement(confined::Error::Oversize { max_len: 4, .. }))
        ));
        assert!(matches!(
            oversize_tight.strict_serialized_len(),
            Err(SerializeError::Confinement(confined::Error::Oversize { max_len: 4, .. }))
        ));

        let mut limited_reader = StrictReader::in_memory::<4>(serialized.as_slice());
        assert!(matches!(
            NoStdPacket::strict_decode(&mut limited_reader),
            Err(DecodeError::Confinement(confined::Error::Oversize { max_len: 4, .. }))
        ));

        let truncated = Confined::<Vec<u8>, 0, 256>::try_from(serialized[..3].to_vec()).unwrap();
        let eof_err = NoStdPacket::from_strict_serialized(truncated);
        match eof_err {
            Err(DeserializeError::Decode(DecodeError::Io(err))) => {
                assert_eq!(err.kind(), ErrorKind::UnexpectedEof);
                assert_eq!(ConfinedIoError::from_amplify_error(&err), None);
            }
            other => panic!("expected UnexpectedEof, got {other:?}"),
        }

        let mut extra = serialized.release();
        extra.push(0xFF);
        let extra_confined = Confined::<Vec<u8>, 0, 256>::try_from(extra).unwrap();
        let trailing_err = NoStdPacket::from_strict_serialized(extra_confined);
        assert_eq!(trailing_err, Err(DeserializeError::DataNotEntirelyConsumed));

        // Stream adapters over amplify_io::CursorDeque and fixed slices in no_std
        let mut dq_writer = StrictWriter::stream::<256>(CursorDeque::new(VecDeque::new()));
        dq_writer = packet.strict_encode(dq_writer).unwrap();
        let mut dq_cursor = dq_writer.unbox().release();
        dq_cursor.set_position(0);
        let mut dq_reader = StrictReader::stream::<256>(dq_cursor);
        let from_dq = NoStdPacket::strict_decode(&mut dq_reader).unwrap();
        assert_eq!(
            from_dq.payload,
            Payload::Tuple(u24::with(0x123456), 0, u256::from(0xdeadbeef_u64))
        );

        let mut tiny_slice = [0u8; 2];
        let slice_writer = StrictWriter::stream::<64>(&mut tiny_slice[..]);
        let write_err = packet.strict_encode(slice_writer).unwrap_err();
        assert_eq!(write_err.kind(), ErrorKind::WriteZero);
    }

    #[cfg(feature = "std")]
    #[test]
    fn std_stream_serialize_and_deserialize_preserve_stream_bounds() {
        extern crate std;
        use std::io::Read as _;

        // Custom std::io::{Read, Write} stream not in amplify_io's concrete impl list
        struct CustomStdStream(std::io::Cursor<Vec<u8>>);
        impl std::io::Read for CustomStdStream {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> { self.0.read(buf) }
        }
        impl std::io::Write for CustomStdStream {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> { self.0.write(buf) }
            fn flush(&mut self) -> std::io::Result<()> { self.0.flush() }
        }

        let packet = NoStdPacket {
            mode: Mode::Alpha,
            signed_big: i256::from(7i64),
            label: ConfinedAscii::try_from_str("std_check").unwrap(),
            items: Confined::try_from(vec![1u16, 2]).unwrap(),
            payload: Payload::Empty,
        };

        let mut raw = Vec::new();
        let ser_len = packet.strict_serialize(&mut raw).unwrap();
        assert_eq!(ser_len, raw.len());
        let decoded = NoStdPacket::strict_deserialize(std::io::Cursor::new(&raw)).unwrap();
        assert_eq!(decoded, packet);

        // StrictWriter::std_stream & StrictReader::std_stream over arbitrary std::io types
        let custom_w =
            StrictWriter::std_stream::<256>(CustomStdStream(std::io::Cursor::new(Vec::new())));
        let mut custom_inner =
            packet.strict_encode(custom_w).unwrap().unbox().release().into_inner();
        custom_inner.0.set_position(0);
        let mut custom_r = StrictReader::std_stream::<256>(custom_inner);
        assert_eq!(NoStdPacket::strict_decode(&mut custom_r).unwrap(), packet);

        let _ = StrictReader::stdin::<64>;
        let _ = StrictWriter::stdout::<64>;
        let _ = StrictWriter::stderr::<64>;

        // Live open std::io::pipe() exchanging multiple framed packets without closing EOF
        let (mut pipe_r, mut pipe_w) = std::io::pipe().unwrap();
        let packet2 = NoStdPacket {
            mode: Mode::Beta,
            signed_big: i256::from(-1i64),
            label: ConfinedAscii::try_from_str("second_msg").unwrap(),
            items: Confined::try_from(vec![99u16]).unwrap(),
            payload: Payload::Empty,
        };
        let w1 = packet.strict_serialize(&mut pipe_w).unwrap();
        let w2 = packet2.strict_serialize(&mut pipe_w).unwrap();
        assert_eq!(w1, packet.strict_serialized_len().unwrap());
        assert_eq!(w2, packet2.strict_serialized_len().unwrap());
        // Writer half `pipe_w` is still alive (no EOF), yet strict_decode_stream completes
        // immediately!
        assert_eq!(NoStdPacket::strict_decode_stream(&mut pipe_r).unwrap(), packet);
        assert_eq!(NoStdPacket::strict_decode_stream(&mut pipe_r).unwrap(), packet2);
        // Once a final packet is written and pipe_w is closed, strict_deserialize verifies EOF.
        packet.strict_serialize(&mut pipe_w).unwrap();
        drop(pipe_w);
        assert_eq!(NoStdPacket::strict_deserialize(&mut pipe_r).unwrap(), packet);

        let mut cursor = std::io::Cursor::new(&[8u8, 1, 2, 3, 4, 5, 6, 7, 8]);
        let err = TightPacket::strict_deserialize(&mut cursor).unwrap_err();
        assert!(matches!(
            err,
            DeserializeError::Decode(DecodeError::Confinement(confined::Error::Oversize {
                max_len: 4,
                ..
            }))
        ));
        assert!(cursor.position() <= 4);

        let oversize_tight = TightPacket(Confined::try_from(vec![1u8, 2, 3, 4]).unwrap());
        let mut sink_vec = Vec::new();
        assert!(matches!(
            oversize_tight.strict_serialize(&mut sink_vec),
            Err(SerializeError::Confinement(confined::Error::Oversize { max_len: 4, .. }))
        ));

        let mut with_trailing = raw;
        with_trailing.push(0xAA);
        let mut trailing_cursor = std::io::Cursor::new(&with_trailing);
        assert_eq!(
            NoStdPacket::strict_deserialize(&mut trailing_cursor),
            Err(DeserializeError::DataNotEntirelyConsumed)
        );
        let mut rest = Vec::new();
        trailing_cursor.read_to_end(&mut rest).unwrap();
        assert!(rest.is_empty());
    }
}
