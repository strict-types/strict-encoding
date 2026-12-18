#![no_main]
#![forbid(unsafe_code)]

use std::num::{NonZeroU128, NonZeroU16, NonZeroU32, NonZeroU64, NonZeroU8};

use amplify::ascii::{AlphaNumUnderscore, AlphaUpper, AsciiString};
use amplify::confined::{Confined, ConfinedAscii};
use amplify::num::{i1024, i256, u1, u1024, u2, u24, u256, u3, u4, u40, u48, u5, u56, u6, u7};
use libfuzzer_sys::fuzz_target;
use strict_encoding::{MaxLen, StrictDecode, StrictDeserialize, StrictEncode, StrictSerialize};

fn assert_canonical<T>(data: &[u8])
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
        }
    }
}

fuzz_target!(|data: &[u8]| {
    assert_canonical::<bool>(data);
    assert_canonical::<u1>(data);
    assert_canonical::<u2>(data);
    assert_canonical::<u3>(data);
    assert_canonical::<u4>(data);
    assert_canonical::<u5>(data);
    assert_canonical::<u6>(data);
    assert_canonical::<u7>(data);
    assert_canonical::<u24>(data);
    assert_canonical::<u40>(data);
    assert_canonical::<u48>(data);
    assert_canonical::<u56>(data);
    assert_canonical::<u256>(data);
    assert_canonical::<u1024>(data);
    assert_canonical::<i256>(data);
    assert_canonical::<i1024>(data);
    assert_canonical::<NonZeroU8>(data);
    assert_canonical::<NonZeroU16>(data);
    assert_canonical::<NonZeroU32>(data);
    assert_canonical::<NonZeroU64>(data);
    assert_canonical::<NonZeroU128>(data);
    assert_canonical::<Option<NonZeroU32>>(data);
    assert_canonical::<Confined<String, 0, 512>>(data);
    assert_canonical::<Confined<AsciiString, 0, 512>>(data);
    assert_canonical::<ConfinedAscii<1, 64, AlphaUpper, AlphaNumUnderscore>>(data);
});
