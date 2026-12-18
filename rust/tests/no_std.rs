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

use amplify::ascii::{AlphaNumUnderscore, AsciiError, InvalidAsciiChar};
use amplify::confined::{self, Confined, ConfinedAscii, ConfinedAsciiError};
use amplify::num::u256;
use strict_encoding::{
    ConfinedIoError, DecodeError, DeserializeError, IoError, SerializeError, StrictDecode,
    StrictEncode, StrictReader, StrictWriter,
};

fn assert_core_error<E: CoreError>() {}

#[test]
fn errors_implement_core_error() {
    assert_core_error::<IoError>();
    assert_core_error::<DecodeError>();
    assert_core_error::<SerializeError>();
    assert_core_error::<DeserializeError>();
    assert_core_error::<AsciiError>();
    assert_core_error::<InvalidAsciiChar>();
    assert_core_error::<ConfinedAsciiError>();
}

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

    // StrictReader confinement limits and ReadCounter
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

#[cfg(feature = "derive")]
mod derived {
    use alloc::collections::VecDeque;
    use alloc::vec;
    use alloc::vec::Vec;

    use amplify::ascii::{AlphaNumUnderscore, AlphaUpper};
    use amplify::confined::{self, Confined, ConfinedAscii};
    use amplify::num::{i256, u1, u24, u256};
    use amplify::Bytes32;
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

        // Sink and counter writers match serialized byte length
        let sink = StrictWriter::sink::<256>();
        let _ = packet.strict_encode(sink).unwrap();

        let counter = StrictWriter::counter::<256>();
        let counted_len = packet.strict_encode(counter).unwrap().unbox().count();
        let expected_len = packet.strict_serialized_len().unwrap();
        let serialized = packet.to_strict_serialized().unwrap();
        assert_eq!(counted_len, expected_len);
        assert_eq!(serialized.len(), expected_len);

        // Skipped field in Payload::Tuple decodes back as Default::default() (0)
        let decoded = NoStdPacket::from_strict_serialized(serialized.clone()).unwrap();
        assert_eq!(
            decoded.payload,
            Payload::Tuple(u24::with(0x123456), 0, u256::from(0xdeadbeef_u64))
        );

        // Write and length limit enforcement unify under SerializeError::Confinement
        let oversize_tight = TightPacket(Confined::try_from(vec![1u8, 2, 3, 4]).unwrap());
        assert!(matches!(
            oversize_tight.to_strict_serialized(),
            Err(SerializeError::Confinement(confined::Error::Oversize { max_len: 4, .. }))
        ));
        assert!(matches!(
            oversize_tight.strict_serialized_len(),
            Err(SerializeError::Confinement(confined::Error::Oversize { max_len: 4, .. }))
        ));

        // Read limit enforcement unifies under DecodeError::Confinement
        let mut limited_reader = StrictReader::in_memory::<4>(serialized.as_slice());
        assert!(matches!(
            NoStdPacket::strict_decode(&mut limited_reader),
            Err(DecodeError::Confinement(confined::Error::Oversize { max_len: 4, .. }))
        ));

        // Unexpected EOF enforcement still surfaces as DecodeError::Io
        let truncated = Confined::<Vec<u8>, 0, 256>::try_from(serialized[..3].to_vec()).unwrap();
        let eof_err = NoStdPacket::from_strict_serialized(truncated);
        match eof_err {
            Err(DeserializeError::Decode(DecodeError::Io(err))) => {
                assert_eq!(err.kind(), ErrorKind::UnexpectedEof);
                assert_eq!(ConfinedIoError::from_amplify_error(&err), None);
            }
            other => panic!("expected UnexpectedEof, got {other:?}"),
        }

        // Trailing unconsumed bytes detection
        let mut extra = serialized.release();
        extra.push(0xFF);
        let extra_confined = Confined::<Vec<u8>, 0, 256>::try_from(extra).unwrap();
        let trailing_err = NoStdPacket::from_strict_serialized(extra_confined);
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
        assert_eq!(write_err.kind(), ErrorKind::WriteZero);
    }

    #[cfg(feature = "std")]
    #[test]
    fn std_stream_serialize_and_deserialize_preserve_stream_bounds() {
        extern crate std;
        use std::io::Read as _;

        let packet = NoStdPacket {
            mode: Mode::Alpha,
            signed_big: i256::from(7i64),
            label: ConfinedAscii::try_from_str("std_check").unwrap(),
            items: Confined::try_from(vec![1u16, 2]).unwrap(),
            payload: Payload::Empty,
        };

        let mut raw = Vec::new();
        packet.strict_serialize(&mut raw).unwrap();
        let decoded = NoStdPacket::strict_deserialize(std::io::Cursor::new(&raw)).unwrap();
        assert_eq!(decoded, packet);

        // Oversize limit rejects without over-reading past MaxLen from the inner reader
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

        // Stream serialize also enforces MaxLen
        let oversize_tight = TightPacket(Confined::try_from(vec![1u8, 2, 3, 4]).unwrap());
        let mut sink_vec = Vec::new();
        assert!(matches!(
            oversize_tight.strict_serialize(&mut sink_vec),
            Err(SerializeError::Confinement(confined::Error::Oversize { max_len: 4, .. }))
        ));

        // Trailing bytes rejected with DataNotEntirelyConsumed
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
