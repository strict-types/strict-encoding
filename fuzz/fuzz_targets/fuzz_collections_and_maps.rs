#![no_main]
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use amplify::confined::{Confined, HeaplessDeque, HeaplessString, HeaplessVec};
use libfuzzer_sys::fuzz_target;
use strict_encoding::{
    MaxLen, StrictDecode, StrictDeserialize, StrictEncode, StrictReader, StrictSerialize,
};

fn assert_canonical_collection<T>(data: &[u8])
where T: StrictEncode + StrictDecode + Eq + core::fmt::Debug {
    struct Wrap<T>(T);
    impl<T: StrictEncode> StrictEncode for Wrap<T> {
        fn strict_encode<W: strict_encoding::WriteRaw>(
            &self,
            writer: W,
        ) -> Result<W, strict_encoding::IoError> {
            self.0.strict_encode(writer)
        }
    }
    impl<T: StrictDecode> StrictDecode for Wrap<T> {
        fn strict_decode(
            reader: &mut impl strict_encoding::ReadRaw,
        ) -> Result<Self, strict_encoding::DecodeError> {
            T::strict_decode(reader).map(Self)
        }
    }
    impl<T: StrictEncode> StrictSerialize for Wrap<T> {
        type MaxLen = MaxLen<4096>;
    }
    impl<T: StrictEncode + StrictDecode> StrictDeserialize for Wrap<T> {}

    if let Ok(confined) = Confined::<Vec<u8>, 0, 4096>::try_from(data.to_vec()) {
        if let Ok(decoded) = Wrap::<T>::from_strict_serialized(confined) {
            let reencoded = decoded.to_strict_serialized().expect("canonical re-encode");
            assert_eq!(reencoded.as_slice(), data);
            let from_stream =
                Wrap::<T>::strict_deserialize_io(data).expect("stream deserialize parity");
            assert_eq!(from_stream.0, decoded.0);
        }
    }
}

fuzz_target!(|data: &[u8]| {
    assert_canonical_collection::<Confined<Vec<u16>, 0, 1024>>(data);
    assert_canonical_collection::<Confined<VecDeque<u32>, 0, 512>>(data);
    assert_canonical_collection::<Confined<BTreeSet<u16>, 0, 256>>(data);
    assert_canonical_collection::<Confined<BTreeMap<u16, Confined<Vec<u8>, 0, 64>>, 0, 128>>(data);
    assert_canonical_collection::<[Confined<Vec<u8>, 0, 32>; 4]>(data);
    assert_canonical_collection::<HeaplessVec<u16, 16, 0, 16>>(data);
    assert_canonical_collection::<HeaplessDeque<u8, 16, 0, 16>>(data);
    assert_canonical_collection::<HeaplessString<32, 0, 32>>(data);

    // Zero-wire-size elements in hostile collections must never spin or succeed when len > 0
    let mut r = StrictReader::in_memory::<4096>(data);
    if let Ok(units) = Confined::<Vec<()>, 0, { u32::MAX as usize }>::strict_decode(&mut r) {
        assert!(units.is_empty());
    }
    let mut r = StrictReader::in_memory::<4096>(data);
    if let Ok(unit_set) = Confined::<BTreeSet<()>, 0, { u32::MAX as usize }>::strict_decode(&mut r)
    {
        assert!(unit_set.is_empty());
    }
    let mut r = StrictReader::in_memory::<4096>(data);
    if let Ok(unit_map) =
        Confined::<BTreeMap<(), ()>, 0, { u32::MAX as usize }>::strict_decode(&mut r)
    {
        assert!(unit_map.is_empty());
    }
});
