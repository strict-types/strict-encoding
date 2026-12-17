// Strict encoding library for deterministic binary serialization.
//
// SPDX-License-Identifier: Apache-2.0

#![no_std]

extern crate alloc;

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::error::Error as CoreError;

use amplify::confined::Confined;
use amplify::num::{i256, u24, u256};
use amplify::Bytes32;
use strict_encoding::stl::AlphaNumLodash;
use strict_encoding::{
    DecodeError, DeserializeError, Ident, InvalidRString, RString, ReadError, SerializeError,
    StrictDecode, StrictDeserialize, StrictDumb, StrictEncode, StrictReader, StrictSerialize,
    StrictType, StrictWriter, VariantError, WriteError,
};

const TEST_LIB: &str = "NoStdTestLib";

fn assert_core_error<E: CoreError>() {}

#[test]
fn errors_implement_core_error() {
    assert_core_error::<ReadError>();
    assert_core_error::<WriteError>();
    assert_core_error::<DecodeError>();
    assert_core_error::<SerializeError>();
    assert_core_error::<DeserializeError>();
    assert_core_error::<VariantError<u8>>();
    assert_core_error::<InvalidRString>();
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = TEST_LIB, tags = repr, into_u8, try_from_u8)]
#[repr(u8)]
enum Mode {
    #[strict_type(dumb)]
    Alpha = 1,
    Beta = 2,
}

#[derive(Clone, PartialEq, Eq, Debug)]
#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = TEST_LIB, tags = custom)]
enum Payload {
    #[strict_type(tag = 0x10)]
    Empty,
    #[strict_type(tag = 0x20)]
    Tuple(u24, #[strict_type(skip)] u16, u256),
    #[strict_type(tag = 0x30, dumb)]
    Named {
        #[strict_type(dumb = Ident::from("default_id"))]
        r#type: Ident,
        hash: Bytes32,
        #[strict_type(skip)]
        transient: Vec<u8>,
    },
}

#[derive(Clone, PartialEq, Eq, Debug)]
#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]
#[strict_type(lib = TEST_LIB, rename = "Packet")]
struct NoStdPacket {
    mode: Mode,
    signed_big: i256,
    label: RString<AlphaNumLodash, AlphaNumLodash, 1, 16>,
    items: Confined<Vec<u16>, 0, 8>,
    payload: Payload,
}

impl StrictSerialize for NoStdPacket {}
impl StrictDeserialize for NoStdPacket {}

#[test]
fn no_std_roundtrip_and_limits() {
    let dumb = NoStdPacket::strict_dumb();
    let dumb_bytes = dumb.to_strict_serialized::<256>().unwrap();
    let dumb_len = dumb.strict_serialized_len::<256>().unwrap();
    assert_eq!(dumb_bytes.len(), dumb_len);
    let dumb_decoded = NoStdPacket::from_strict_serialized::<256>(dumb_bytes).unwrap();
    assert_eq!(dumb_decoded, dumb);

    let packet = NoStdPacket {
        mode: Mode::Beta,
        signed_big: i256::from(-42i64),
        label: RString::from("node_01"),
        items: Confined::try_from(vec![10u16, 20, 30]).unwrap(),
        payload: Payload::Tuple(u24::with(0x123456), 999, u256::from(0xdeadbeef_u64)),
    };

    // Sink writer succeeds within bound
    let sink = StrictWriter::sink::<256>();
    let _ = packet.strict_encode(sink).unwrap();

    // Counter matches serialized byte length
    let expected_len = packet.strict_serialized_len::<256>().unwrap();
    let serialized = packet.to_strict_serialized::<256>().unwrap();
    assert_eq!(serialized.len(), expected_len);

    // Skipped field in Payload::Tuple decodes back as Default::default() (0)
    let decoded = NoStdPacket::from_strict_serialized::<256>(serialized.clone()).unwrap();
    assert_eq!(decoded.payload, Payload::Tuple(u24::with(0x123456), 0, u256::from(0xdeadbeef_u64)));

    // Write limit enforcement
    let too_small = packet.to_strict_serialized::<4>();
    assert!(matches!(too_small, Err(SerializeError::Write(WriteError::MaxLengthExceeded(4)))));

    // Read limit enforcement
    let mut limited_reader = StrictReader::in_memory::<4>(serialized.as_slice());
    let read_err = NoStdPacket::strict_decode(&mut limited_reader);
    assert!(matches!(read_err, Err(DecodeError::Read(ReadError::MaxLengthExceeded(4)))));

    // Unexpected EOF enforcement
    let truncated = Confined::<Vec<u8>, 0, 256>::try_from(serialized[..3].to_vec()).unwrap();
    let eof_err = NoStdPacket::from_strict_serialized::<256>(truncated);
    assert!(matches!(
        eof_err,
        Err(DeserializeError::Decode(DecodeError::Read(ReadError::UnexpectedEof)))
    ));

    // Trailing unconsumed bytes detection
    let mut extra = serialized.release();
    extra.push(0xFF);
    let extra_confined = Confined::<Vec<u8>, 0, 256>::try_from(extra).unwrap();
    let trailing_err = NoStdPacket::from_strict_serialized::<256>(extra_confined);
    assert_eq!(trailing_err, Err(DeserializeError::DataNotEntirelyConsumed));

    // ReadCounter reader counts decoded structure size
    let mut counter_reader = StrictReader::counter::<256>();
    let _ = u256::strict_decode(&mut counter_reader).unwrap();
    assert_eq!(counter_reader.unbox().unconfine().count, 32);

    // Confined<String> roundtrip in no_std
    let s = Confined::<String, 0, 16>::try_from(String::from("hello")).unwrap();
    let mut w = StrictWriter::in_memory::<32>();
    w = s.strict_encode(w).unwrap();
    let raw = w.unbox().unconfine();
    let mut r = StrictReader::in_memory::<32>(&raw);
    let s2 = Confined::<String, 0, 16>::strict_decode(&mut r).unwrap();
    assert_eq!(s, s2);
    assert!(r.into_cursor().is_eof());
}
