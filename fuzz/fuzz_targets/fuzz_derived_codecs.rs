#![no_main]
#![forbid(unsafe_code)]

use std::num::NonZeroU16;

use amplify::ascii::{AlphaNumUnderscore, AlphaUpper};
use amplify::confined::{Confined, ConfinedAscii};
use amplify::num::u24;
use libfuzzer_sys::fuzz_target;
use strict_encoding::{StrictDecode, StrictDeserialize, StrictEncode, StrictSerialize};

#[derive(Copy, Clone, PartialEq, Eq, Debug, StrictEncode, StrictDecode)]
#[strict_type(tags = repr)]
#[repr(u16)]
enum FuzzMode {
    Fast = 0,
    Safe = 1,
    Max = 255,
}

#[derive(Clone, PartialEq, Eq, Debug, StrictEncode, StrictDecode)]
#[strict_type(tags = custom, rename = "FuzzUnion")]
enum FuzzUnion<T> {
    #[strict_type(tag = 0x01)]
    Empty,
    #[strict_type(tag = 0x10)]
    Tuple(u24, #[strict_type(skip)] u32, T),
    #[strict_type(tag = 0x20)]
    Named {
        id: NonZeroU16,
        name: ConfinedAscii<1, 32, AlphaUpper, AlphaNumUnderscore>,
        #[strict_type(skip)]
        cache: Vec<T>,
    },
}

#[derive(
    Clone,
    PartialEq,
    Eq,
    Debug,
    StrictEncode,
    StrictDecode,
    StrictSerialize,
    StrictDeserialize
)]
#[strict_type(max_len = 4096)]
struct FuzzPacket {
    mode: FuzzMode,
    items: Confined<Vec<u16>, 0, 64>,
    payload: FuzzUnion<u64>,
    #[strict_type(skip)]
    local_seq: u64,
}

fuzz_target!(|data: &[u8]| {
    if let Ok(confined) = Confined::<Vec<u8>, 0, 4096>::try_from(data.to_vec()) {
        if let Ok(pkt) = FuzzPacket::from_strict_serialized(confined) {
            assert_eq!(pkt.local_seq, 0);
            let reencoded = pkt.to_strict_serialized().expect("canonical re-encode");
            assert_eq!(reencoded.as_slice(), data);
        }
    }
});
