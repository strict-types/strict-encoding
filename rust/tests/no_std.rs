// Strict encoding library for deterministic binary serialization.
//
// SPDX-License-Identifier: Apache-2.0

#![no_std]
#![forbid(unsafe_code)]
#![deny(unused_imports, dead_code, warnings)]

extern crate alloc;

use alloc::collections::{BTreeMap, BTreeSet, VecDeque};
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::error::Error as CoreError;

use amplify::confined::{self, AlphaNumLodash, Confined};
use amplify::num::u256;
use strict_encoding::{
    CharsetError, DecodeError, DeserializeError, InvalidRString, IoError, RString, SerializeError,
    StrictDecode, StrictEncode, StrictReader, StrictWriter,
};

fn assert_core_error<E: CoreError>() {}

#[test]
fn errors_implement_core_error() {
    assert_core_error::<IoError>();
    assert_core_error::<DecodeError>();
    assert_core_error::<SerializeError>();
    assert_core_error::<DeserializeError>();
    assert_core_error::<CharsetError>();
    assert_core_error::<InvalidRString>();
}

#[test]
fn no_std_core_rstring_confined_and_limits() {
    type Label = RString<AlphaNumLodash, AlphaNumLodash, 1, 16>;

    let label = Label::from("node_01");
    let writer = StrictWriter::in_memory::<32>();
    let raw_label = label.strict_encode(writer).unwrap().unbox().release();
    assert_eq!(raw_label, b"\x07node_01");
    let mut reader = StrictReader::in_memory::<32>(&raw_label);
    assert_eq!(Label::strict_decode(&mut reader).unwrap(), label);
    assert!(reader.into_cursor().is_eof());

    assert!(matches!("bad-hyphen".parse::<Label>(), Err(InvalidRString::InvalidChar(_, '-', 3))));
    let mut bad_r = StrictReader::in_memory::<32>([3u8, b'a', b'-', b'b']);
    assert!(matches!(Label::strict_decode(&mut bad_r), Err(DecodeError::DataIntegrityError(_))));
    let mut empty_r = StrictReader::in_memory::<32>([0u8]);
    assert_eq!(
        Label::strict_decode(&mut empty_r),
        Err(DecodeError::Confinement(confined::Error::Undersize { len: 0, min_len: 1 }))
    );

    // Confined collections in no_std (Vec, VecDeque, BTreeSet, BTreeMap, String)
    let vec_items = Confined::<Vec<u16>, 0, 8>::try_from(vec![10u16, 20, 30]).unwrap();
    let mut dq = VecDeque::new();
    dq.push_back(2u8);
    dq.push_front(1u8);
    let dq_items = Confined::<VecDeque<u8>, 0, 8>::try_from(dq).unwrap();
    let set_items = Confined::<BTreeSet<u16>, 0, 8>::try_from(BTreeSet::from([1u16, 5])).unwrap();
    let map_items =
        Confined::<BTreeMap<u8, u16>, 0, 8>::try_from(BTreeMap::from([(1u8, 100u16), (2, 200)]))
            .unwrap();
    let text = Confined::<String, 0, 16>::try_from(String::from("hello")).unwrap();

    let tuple = (&vec_items, &dq_items, &set_items, &map_items, &text);

    // Sink and counter writers within and exceeding confinement bounds
    let sink = StrictWriter::sink::<64>();
    let _ = tuple.strict_encode(sink).unwrap();

    let counter = StrictWriter::counter::<64>();
    let counted_len = tuple.strict_encode(counter).unwrap().unbox().count();

    let encoded = tuple.strict_encode(StrictWriter::in_memory::<64>()).unwrap().unbox().release();
    assert_eq!(encoded.len(), counted_len);

    let sink_oversize = tuple.strict_encode(StrictWriter::sink::<4>()).unwrap_err();
    assert!(matches!(
        amplify::io::ConfinedIoError::from_amplify_error(&sink_oversize),
        Some(amplify::io::ConfinedIoError::Oversize { max: 4, .. })
    ));
    let counter_oversize = tuple.strict_encode(StrictWriter::counter::<4>()).unwrap_err();
    assert!(matches!(
        amplify::io::ConfinedIoError::from_amplify_error(&counter_oversize),
        Some(amplify::io::ConfinedIoError::Oversize { max: 4, .. })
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

    // StrictReader confinement limits and ReadCounter
    let mut small_r = StrictReader::in_memory::<4>(&encoded);
    let read_err = <(Confined<Vec<u16>, 0, 8>,)>::strict_decode(&mut small_r).unwrap_err();
    match read_err {
        DecodeError::Io(err) => assert!(matches!(
            amplify::io::ConfinedIoError::from_amplify_error(&err),
            Some(amplify::io::ConfinedIoError::Oversize { max: 4, .. })
        )),
        other => panic!("expected DecodeError::Io(Oversize), got {other:?}"),
    }

    let mut counter_reader = StrictReader::counter::<256>();
    let _ = u256::strict_decode(&mut counter_reader).unwrap();
    let confined_counter = counter_reader.unbox();
    assert_eq!(confined_counter.count(), 32);
    assert_eq!(confined_counter.release().count(), 32);
}

#[cfg(feature = "derive")]
mod derived {
    use alloc::collections::VecDeque;
    use alloc::vec;
    use alloc::vec::Vec;

    use amplify::confined::{AlphaCaps, AlphaNumLodash, Confined};
    use amplify::num::{i256, u1, u24, u256};
    use amplify::Bytes32;
    use strict_encoding::{
        DecodeError, DeserializeError, RString, SerializeError, StrictDecode, StrictDeserialize,
        StrictEncode, StrictReader, StrictSerialize, StrictWriter,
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
            #[strict_type(dumb = RString::from("Default_Id"))]
            r#type: RString<AlphaCaps, AlphaNumLodash, 1, 16>,
            hash: Bytes32,
            #[strict_type(skip)]
            transient: Vec<u8>,
        },
    }

    #[derive(Clone, PartialEq, Eq, Debug)]
    #[derive(StrictEncode, StrictDecode)]
    #[strict_type(lib = "NoStdTestLib", rename = "Packet")]
    struct NoStdPacket {
        mode: Mode,
        signed_big: i256,
        label: RString<AlphaNumLodash, AlphaNumLodash, 1, 16>,
        items: Confined<Vec<u16>, 0, 8>,
        payload: Payload,
    }

    impl StrictSerialize for NoStdPacket {}
    impl StrictDeserialize for NoStdPacket {}

    #[derive(Clone, PartialEq, Eq, Debug)]
    #[derive(StrictEncode, StrictDecode)]
    struct BinaryFrame(bool, u1, [u8; 4]);

    #[test]
    fn no_std_roundtrip_and_limits() {
        // Zero-attribute binary struct roundtrip
        let frame = BinaryFrame(true, u1::with(1), [0xDE, 0xAD, 0xBE, 0xEF]);
        let frame_raw =
            frame.strict_encode(StrictWriter::in_memory::<16>()).unwrap().unbox().release();
        assert_eq!(frame_raw, [1, 1, 0xDE, 0xAD, 0xBE, 0xEF]);
        let mut frame_r = StrictReader::in_memory::<16>(&frame_raw);
        assert_eq!(BinaryFrame::strict_decode(&mut frame_r).unwrap(), frame);
        assert!(frame_r.into_cursor().is_eof());

        // Unknown enum and union tags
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

        // Payload::Named roundtrip with skipped field reset to Default
        let named_packet = NoStdPacket {
            mode: Mode::Alpha,
            signed_big: i256::from(0i64),
            label: RString::from("named_pkt"),
            items: Confined::new(),
            payload: Payload::Named {
                r#type: RString::from("Asset_Type"),
                hash: Bytes32::from([0xABu8; 32]),
                transient: vec![1, 2, 3],
            },
        };
        let named_bytes = named_packet.to_strict_serialized::<256>().unwrap();
        let named_len = named_packet.strict_serialized_len::<256>().unwrap();
        assert_eq!(named_bytes.len(), named_len);
        let named_decoded = NoStdPacket::from_strict_serialized::<256>(named_bytes).unwrap();
        assert_eq!(named_decoded.payload, Payload::Named {
            r#type: RString::from("Asset_Type"),
            hash: Bytes32::from([0xABu8; 32]),
            transient: Vec::new(),
        });

        let packet = NoStdPacket {
            mode: Mode::Beta,
            signed_big: i256::from(-42i64),
            label: RString::from("node_01"),
            items: Confined::try_from(vec![10u16, 20, 30]).unwrap(),
            payload: Payload::Tuple(u24::with(0x123456), 999, u256::from(0xdeadbeef_u64)),
        };

        // Sink and counter writers match serialized byte length
        let sink = StrictWriter::sink::<256>();
        let _ = packet.strict_encode(sink).unwrap();

        let counter = StrictWriter::counter::<256>();
        let counted_len = packet.strict_encode(counter).unwrap().unbox().count();
        let expected_len = packet.strict_serialized_len::<256>().unwrap();
        let serialized = packet.to_strict_serialized::<256>().unwrap();
        assert_eq!(counted_len, expected_len);
        assert_eq!(serialized.len(), expected_len);

        // Skipped field in Payload::Tuple decodes back as Default::default() (0)
        let decoded = NoStdPacket::from_strict_serialized::<256>(serialized.clone()).unwrap();
        assert_eq!(
            decoded.payload,
            Payload::Tuple(u24::with(0x123456), 0, u256::from(0xdeadbeef_u64))
        );

        // Write limit enforcement
        let too_small = packet.to_strict_serialized::<4>();
        match too_small {
            Err(SerializeError::Io(err)) => assert!(matches!(
                amplify::io::ConfinedIoError::from_amplify_error(&err),
                Some(amplify::io::ConfinedIoError::Oversize { max: 4, .. })
            )),
            other => panic!("expected SerializeError::Io(Oversize), got {other:?}"),
        }

        // Read limit enforcement
        let mut limited_reader = StrictReader::in_memory::<4>(serialized.as_slice());
        let read_err = NoStdPacket::strict_decode(&mut limited_reader);
        match read_err {
            Err(DecodeError::Io(err)) => assert!(matches!(
                amplify::io::ConfinedIoError::from_amplify_error(&err),
                Some(amplify::io::ConfinedIoError::Oversize { max: 4, .. })
            )),
            other => panic!("expected DecodeError::Io(Oversize), got {other:?}"),
        }

        // Unexpected EOF enforcement
        let truncated = Confined::<Vec<u8>, 0, 256>::try_from(serialized[..3].to_vec()).unwrap();
        let eof_err = NoStdPacket::from_strict_serialized::<256>(truncated);
        match eof_err {
            Err(DeserializeError::Decode(DecodeError::Io(err))) => {
                assert_eq!(err.kind(), amplify::io::ErrorKind::UnexpectedEof);
                assert_eq!(amplify::io::ConfinedIoError::from_amplify_error(&err), None);
            }
            other => panic!("expected UnexpectedEof, got {other:?}"),
        }

        // Trailing unconsumed bytes detection
        let mut extra = serialized.release();
        extra.push(0xFF);
        let extra_confined = Confined::<Vec<u8>, 0, 256>::try_from(extra).unwrap();
        let trailing_err = NoStdPacket::from_strict_serialized::<256>(extra_confined);
        assert_eq!(trailing_err, Err(DeserializeError::DataNotEntirelyConsumed));

        // Stream adapters over amplify::io::CursorDeque and fixed slices in no_std
        let mut dq_writer =
            StrictWriter::stream::<256>(amplify::io::CursorDeque::new(VecDeque::new()));
        dq_writer = packet.strict_encode(dq_writer).unwrap();
        let mut dq_cursor = dq_writer.unbox().release();
        dq_cursor.set_position(0);
        let mut dq_reader = StrictReader::stream::<256>(dq_cursor);
        let from_dq = NoStdPacket::strict_decode(&mut dq_reader).unwrap();
        assert_eq!(
            from_dq.payload,
            Payload::Tuple(u24::with(0x123456), 0, u256::from(0xdeadbeef_u64))
        );

        // Underlying no_std stream I/O error surfaces as IoError
        let mut tiny_slice = [0u8; 2];
        let slice_writer = StrictWriter::stream::<64>(&mut tiny_slice[..]);
        let write_err = packet.strict_encode(slice_writer).unwrap_err();
        assert_eq!(write_err.kind(), amplify::io::ErrorKind::WriteZero);
    }

    #[cfg(feature = "std")]
    #[test]
    fn std_stream_serialize_and_deserialize_preserve_stream_bounds() {
        extern crate std;
        use std::io::Read as _;

        let packet = NoStdPacket {
            mode: Mode::Alpha,
            signed_big: i256::from(7i64),
            label: RString::from("std_check"),
            items: Confined::try_from(vec![1u16, 2]).unwrap(),
            payload: Payload::Empty,
        };

        let mut raw = Vec::new();
        packet.strict_serialize::<256>(&mut raw).unwrap();
        let decoded = NoStdPacket::strict_deserialize::<256>(std::io::Cursor::new(&raw)).unwrap();
        assert_eq!(decoded, packet);

        // Oversize limit rejects without over-reading past MAX from the inner reader
        let mut cursor = std::io::Cursor::new(&raw);
        let err = NoStdPacket::strict_deserialize::<4>(&mut cursor).unwrap_err();
        match err {
            DeserializeError::Decode(DecodeError::Io(io_err)) => assert!(matches!(
                amplify::io::ConfinedIoError::from_amplify_error(&io_err),
                Some(amplify::io::ConfinedIoError::Oversize { max: 4, .. })
            )),
            other => panic!("expected Oversize IoError, got {other:?}"),
        }
        assert!(cursor.position() <= 4);

        // Trailing bytes rejected with DataNotEntirelyConsumed
        let mut with_trailing = raw;
        with_trailing.push(0xAA);
        let mut trailing_cursor = std::io::Cursor::new(&with_trailing);
        assert_eq!(
            NoStdPacket::strict_deserialize::<256>(&mut trailing_cursor),
            Err(DeserializeError::DataNotEntirelyConsumed)
        );
        let mut rest = Vec::new();
        trailing_cursor.read_to_end(&mut rest).unwrap();
        assert!(rest.is_empty());
    }
}
