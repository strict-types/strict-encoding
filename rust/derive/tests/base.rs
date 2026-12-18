// Derivation macro library for strict encoding.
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

#![allow(dead_code, unused_braces)]
#![deny(
    non_upper_case_globals,
    non_camel_case_types,
    non_snake_case,
    unused_mut,
    unused_imports,
    unreachable_patterns
)]

mod common;

use std::convert::Infallible;
use std::num::NonZeroU16;

use amplify::confined::{small_vec, Confined};
use amplify::num::u24;
use strict_encoding::{
    DecodeError, DeserializeError, MaxLen, SerializeError, SerializedBytes, StrictDecode,
    StrictDeserialize, StrictEncode, StrictMaxLen, StrictReader, StrictSerialize,
};
use strict_encoding_test::test_encoding_roundtrip;

const TEST_LIB: &str = "TestLib";

#[test]
fn wrapper_and_tuple_structs() -> common::Result {
    // Binary-only derive with zero attributes
    #[derive(Clone, PartialEq, Eq, Debug, StrictEncode, StrictDecode)]
    struct ShortLen(u16);

    test_encoding_roundtrip::<_, 16>(&ShortLen(0x0102), [0x02, 0x01])?;

    // Full StrictType/StrictDumb attribute coexistence on tuple struct
    #[derive(Clone, PartialEq, Eq, Debug, StrictEncode, StrictDecode)]
    #[strict_type(lib = TEST_LIB, rename = "RenamedTagged", dumb = TaggedInfo(1, 2))]
    struct TaggedInfo(#[strict_type(dumb = 1)] u16, #[strict_type(dumb = 2)] u64);

    test_encoding_roundtrip::<_, 32>(&TaggedInfo(0x0102, 0x0102_0304_0506_0708), [
        0x02, 0x01, 0x08, 0x07, 0x06, 0x05, 0x04, 0x03, 0x02, 0x01,
    ])?;

    // Skipped unnamed field alongside non-Default field, using both #[strict_type] and
    // #[strict_encoding]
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
    #[strict_encoding(max_len = 16)]
    struct TupleSkip(NonZeroU16, #[strict_type(skip)] u32, #[strict_encoding(skip)] Vec<u8>, u8);

    let orig = TupleSkip(NonZeroU16::new(0x0102).unwrap(), 0xDEAD_BEEF, vec![9, 9], 0x7F);
    let raw = orig.to_strict_serialized().unwrap();
    assert_eq!(raw.as_slice(), &[0x02, 0x01, 0x7F]);
    let decoded = TupleSkip::from_strict_serialized(raw).unwrap();
    assert_eq!(decoded, TupleSkip(NonZeroU16::new(0x0102).unwrap(), 0, Vec::new(), 0x7F));

    Ok(())
}

#[test]
fn named_structs_skipped_and_shadowing_fields() -> common::Result {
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
    #[strict_type(lib = TEST_LIB, rename = "Packet", dumb = Packet::default(), max_len = 32)]
    struct Packet {
        #[strict_type(rename = "typeTag", dumb = 1)]
        r#type: u8,
        reader: u16,
        writer: u32,
        #[strict_type(skip)]
        skipped_str: String,
        tail: NonZeroU16,
    }

    let pkt = Packet {
        r#type: 0xAA,
        reader: 0x0102,
        writer: 0x0304_0506,
        skipped_str: String::from("not_on_wire"),
        tail: NonZeroU16::new(0x0708).unwrap(),
    };
    let raw = pkt.to_strict_serialized().unwrap();
    assert_eq!(raw.as_slice(), &[0xAA, 0x02, 0x01, 0x06, 0x05, 0x04, 0x03, 0x08, 0x07]);

    let decoded = Packet::from_strict_serialized(raw).unwrap();
    assert_eq!(decoded, Packet {
        r#type: 0xAA,
        reader: 0x0102,
        writer: 0x0304_0506,
        skipped_str: String::new(),
        tail: NonZeroU16::new(0x0708).unwrap(),
    });

    Ok(())
}

#[test]
fn tuple_and_struct_generics() -> common::Result {
    #[derive(Clone, PartialEq, Eq, Debug, StrictEncode, StrictDecode)]
    #[strict_type(lib = TEST_LIB)]
    struct Pair<A: StrictEncode + StrictDecode, B: StrictEncode + StrictDecode>(A, B);

    test_encoding_roundtrip::<_, 16>(&Pair(1u8, 0x0203u16), [1, 3, 2])?;

    #[derive(Clone, PartialEq, Eq, Debug, StrictEncode, StrictDecode)]
    #[strict_type(lib = TEST_LIB)]
    struct WhereConstraint<A: TryInto<u8>, B: From<String>>(A, B)
    where
        A: StrictEncode + StrictDecode + From<u8>,
        <A as TryFrom<u8>>::Error: From<Infallible>,
        B: StrictEncode + StrictDecode;

    #[derive(Clone, PartialEq, Eq, Debug, StrictEncode, StrictDecode)]
    struct Field<V: StrictEncode + StrictDecode> {
        tag: u8,
        value: V,
    }

    let f = Field {
        tag: 9,
        value: Confined::<Vec<u8>, 0, 8>::try_from(vec![1u8, 2]).unwrap(),
    };
    test_encoding_roundtrip::<_, 16>(&f, [9, 2, 1, 2])?;

    #[derive(Clone, PartialEq, Eq, Debug, StrictEncode)]
    #[strict_type(lib = TEST_LIB)]
    struct ComplexField<'a, V: StrictEncode>
    where
        for<'b> V: From<&'b str>,
        &'a V: Default,
    {
        tag: u8,
        value: &'a V,
    }
    impl<'a, V: StrictEncode> StrictSerialize for ComplexField<'a, V>
    where
        for<'b> V: From<&'b str>,
        &'a V: Default,
    {
        type MaxLen = MaxLen<64>;
    }

    #[derive(Clone, PartialEq, Eq, Debug, StrictEncode, StrictSerialize)]
    #[strict_type(max_len = 64)]
    struct DerivedBorrow<'a, V> {
        tag: u8,
        value: &'a V,
    }
    let val_u16 = 0x0201u16;
    let db = DerivedBorrow {
        tag: 0x55,
        value: &val_u16,
    };
    assert_eq!(db.to_strict_serialized().unwrap().as_slice(), &[0x55, 0x01, 0x02]);

    // Inferred generic bounds without manual bounds on struct header
    #[derive(Clone, PartialEq, Eq, Debug, Default)]
    struct UnencodedDefault(u8);

    struct UnencodedMarker;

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
    #[strict_type(max_len = 16)]
    struct GenericPair<A, B>(A, #[strict_type(skip)] B);

    let gp = GenericPair(NonZeroU16::new(0x0102).unwrap(), UnencodedDefault(0));
    test_encoding_roundtrip::<_, 16>(&gp, [0x02, 0x01])?;
    let gp_bytes = gp.to_strict_serialized().unwrap();
    assert_eq!(
        GenericPair::<NonZeroU16, UnencodedDefault>::from_strict_serialized(gp_bytes).unwrap(),
        gp
    );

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
    #[strict_type(max_len = 16)]
    struct WithPhantomAndSkipVec<A, Marker> {
        item: A,
        marker: std::marker::PhantomData<Marker>,
        #[strict_type(skip)]
        cache: Vec<A>,
    }

    let wp = WithPhantomAndSkipVec::<NonZeroU16, UnencodedMarker> {
        item: NonZeroU16::new(0x0304).unwrap(),
        marker: std::marker::PhantomData,
        cache: Vec::new(),
    };
    let raw_wp = wp.to_strict_serialized().unwrap();
    assert_eq!(raw_wp.as_slice(), &[0x04, 0x03]);
    let dec_wp =
        WithPhantomAndSkipVec::<NonZeroU16, UnencodedMarker>::from_strict_serialized(raw_wp)
            .unwrap();
    assert_eq!(dec_wp.item, wp.item);
    assert!(dec_wp.cache.is_empty());

    Ok(())
}

#[test]
fn primitive_enums_repr_and_errors() -> common::Result {
    #[derive(Copy, Clone, PartialEq, Eq, Debug, StrictEncode, StrictDecode)]
    #[strict_type(lib = TEST_LIB, tags = repr, into_u8, try_from_u8)]
    #[repr(u8)]
    enum Variants {
        #[strict_type(dumb)]
        One = 5,
        #[strict_type(rename = "second")]
        Two = 6,
        Three = 7,
    }

    test_encoding_roundtrip::<_, 8>(&Variants::One, [5])?;
    test_encoding_roundtrip::<_, 8>(&Variants::Two, [6])?;
    test_encoding_roundtrip::<_, 8>(&Variants::Three, [7])?;

    let mut r = StrictReader::in_memory::<8>([3u8]);
    assert_eq!(
        Variants::strict_decode(&mut r),
        Err(DecodeError::EnumTagNotKnown(String::from("Variants"), 3))
    );

    #[derive(Copy, Clone, PartialEq, Eq, Debug, StrictEncode, StrictDecode)]
    #[strict_type(lib = TEST_LIB, tags = repr, into_u8, try_from_u8)]
    #[repr(u16)]
    enum Cls {
        One = 1,
        #[strict_type(dumb)]
        Two,
        Three,
    }

    test_encoding_roundtrip::<_, 8>(&Cls::One, [1])?;
    test_encoding_roundtrip::<_, 8>(&Cls::Two, [2])?;
    test_encoding_roundtrip::<_, 8>(&Cls::Three, [3])?;

    let mut r = StrictReader::in_memory::<8>([4u8]);
    assert_eq!(
        Cls::strict_decode(&mut r),
        Err(DecodeError::EnumTagNotKnown(String::from("Cls"), 4))
    );

    // Non-Copy primitive enum without #[repr(...)] using const expression discriminants
    const BASE: isize = 10;
    #[derive(Clone, PartialEq, Eq, Debug, StrictEncode, StrictDecode)]
    #[strict_encoding(tags = repr)]
    enum NonCopyPrim {
        Alpha = BASE,
        Beta = BASE + 5,
    }

    test_encoding_roundtrip::<_, 8>(&NonCopyPrim::Alpha, [10])?;
    test_encoding_roundtrip::<_, 8>(&NonCopyPrim::Beta, [15])?;

    Ok(())
}

#[test]
fn enum_associated_order_and_custom_tags() -> common::Result {
    #[derive(
        Copy,
        Clone,
        PartialEq,
        Eq,
        Debug,
        StrictEncode,
        StrictDecode,
        StrictSerialize,
        StrictDeserialize
    )]
    #[strict_type(lib = TEST_LIB, tags = order, max_len = u16::MAX as usize)]
    enum Assoc {
        One {
            hash: [u8; 32],
            ord: u8,
        },
        #[strict_type(tag = 2)]
        Two(u8, u16, u32),
        #[strict_type(dumb, tag = 3)]
        Three,
    }

    test_encoding_roundtrip::<_, 256>(&Assoc::Two(0, 1, 2), [2, 0, 1, 0, 2, 0, 0, 0])?;
    test_encoding_roundtrip::<_, 256>(
        &Assoc::One {
            hash: [0u8; 32],
            ord: 0,
        },
        [0u8; 34],
    )?;
    test_encoding_roundtrip::<_, 16>(&Assoc::Three, [3])?;

    // Unassigned gap tag 1 fails with deterministic UnionTagNotKnown
    assert_eq!(
        Assoc::from_strict_serialized(small_vec![1]),
        Err(strict_encoding::DeserializeError::Decode(DecodeError::UnionTagNotKnown(
            String::from("Assoc"),
            1,
        )))
    );

    // Generic custom-tagged union with skipped tuple/named fields and full attribute coexistence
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
    #[strict_type(
        lib = TEST_LIB,
        rename = "GenericPayload",
        dumb = CustomPayload::Empty,
        tags = custom,
        max_len = 32,
        into_u8,
        try_from_u8
    )]
    enum CustomPayload<T: StrictEncode + StrictDecode> {
        #[strict_type(tag = 0x10, dumb, rename = "empty")]
        Empty,
        #[strict_type(tag = 0x20)]
        Tuple(u24, #[strict_type(skip)] u16, T),
        #[strict_encoding(tag = 0x30)]
        Named {
            #[strict_type(rename = "kindId", dumb = 1)]
            r#type: u8,
            writer: u16,
            reader: T,
            #[strict_type(skip)]
            transient: Vec<u8>,
        },
    }

    test_encoding_roundtrip::<_, 32>(&CustomPayload::<u8>::Empty, [0x10])?;

    let tup = CustomPayload::Tuple(u24::with(0x010203), 999, 0xABu8);
    let raw_tup = tup.to_strict_serialized().unwrap();
    assert_eq!(raw_tup.as_slice(), &[0x20, 0x03, 0x02, 0x01, 0xAB]);
    assert_eq!(
        CustomPayload::<u8>::from_strict_serialized(raw_tup).unwrap(),
        CustomPayload::Tuple(u24::with(0x010203), 0, 0xAB)
    );

    let named = CustomPayload::Named {
        r#type: 7,
        writer: 0x0102,
        reader: 0xFEu8,
        transient: vec![1, 2, 3],
    };
    let raw_named = named.to_strict_serialized().unwrap();
    assert_eq!(raw_named.as_slice(), &[0x30, 7, 0x02, 0x01, 0xFE]);
    assert_eq!(
        CustomPayload::<u8>::from_strict_serialized(raw_named).unwrap(),
        CustomPayload::Named {
            r#type: 7,
            writer: 0x0102,
            reader: 0xFE,
            transient: Vec::new(),
        }
    );

    let mut r = StrictReader::in_memory::<8>([0xFFu8]);
    assert_eq!(
        CustomPayload::<u8>::strict_decode(&mut r),
        Err(DecodeError::UnionTagNotKnown(String::from("GenericPayload"), 0xFF))
    );

    Ok(())
}

macro_rules! define_256_union {
    ($( $v:ident ),+ $(,)?) => {
        #[derive(Clone, PartialEq, Eq, Debug, StrictEncode, StrictDecode)]
        #[strict_type(tags = order)]
        enum FullByteUnion {
            $( $v(u8), )+
        }
    };
}

#[test]
fn full_256_variant_union_compiles_cleanly_and_roundtrips() -> common::Result {
    define_256_union!(
        V0, V1, V2, V3, V4, V5, V6, V7, V8, V9, V10, V11, V12, V13, V14, V15, V16, V17, V18, V19,
        V20, V21, V22, V23, V24, V25, V26, V27, V28, V29, V30, V31, V32, V33, V34, V35, V36, V37,
        V38, V39, V40, V41, V42, V43, V44, V45, V46, V47, V48, V49, V50, V51, V52, V53, V54, V55,
        V56, V57, V58, V59, V60, V61, V62, V63, V64, V65, V66, V67, V68, V69, V70, V71, V72, V73,
        V74, V75, V76, V77, V78, V79, V80, V81, V82, V83, V84, V85, V86, V87, V88, V89, V90, V91,
        V92, V93, V94, V95, V96, V97, V98, V99, V100, V101, V102, V103, V104, V105, V106, V107,
        V108, V109, V110, V111, V112, V113, V114, V115, V116, V117, V118, V119, V120, V121, V122,
        V123, V124, V125, V126, V127, V128, V129, V130, V131, V132, V133, V134, V135, V136, V137,
        V138, V139, V140, V141, V142, V143, V144, V145, V146, V147, V148, V149, V150, V151, V152,
        V153, V154, V155, V156, V157, V158, V159, V160, V161, V162, V163, V164, V165, V166, V167,
        V168, V169, V170, V171, V172, V173, V174, V175, V176, V177, V178, V179, V180, V181, V182,
        V183, V184, V185, V186, V187, V188, V189, V190, V191, V192, V193, V194, V195, V196, V197,
        V198, V199, V200, V201, V202, V203, V204, V205, V206, V207, V208, V209, V210, V211, V212,
        V213, V214, V215, V216, V217, V218, V219, V220, V221, V222, V223, V224, V225, V226, V227,
        V228, V229, V230, V231, V232, V233, V234, V235, V236, V237, V238, V239, V240, V241, V242,
        V243, V244, V245, V246, V247, V248, V249, V250, V251, V252, V253, V254, V255,
    );

    test_encoding_roundtrip::<_, 8>(&FullByteUnion::V0(0x42), [0x00, 0x42])?;
    test_encoding_roundtrip::<_, 8>(&FullByteUnion::V255(0x99), [0xFF, 0x99])?;

    Ok(())
}

mod no_prelude_hygiene {
    #![no_implicit_prelude]
    #![deny(unused_braces)]

    use ::strict_encoding as custom_se;

    pub const HYGIENIC_MAX: usize = 8;

    #[derive(
        ::core::clone::Clone,
        ::core::cmp::PartialEq,
        ::core::cmp::Eq,
        ::core::fmt::Debug,
        ::strict_encoding_derive::StrictEncode,
        ::strict_encoding_derive::StrictDecode,
        ::strict_encoding_derive::StrictSerialize,
        ::strict_encoding_derive::StrictDeserialize
    )]
    #[strict_type(crate = custom_se, max_len = 8)]
    pub struct HygienicStruct {
        pub a: u8,
        #[strict_type(skip)]
        pub skipped: u16,
    }

    #[derive(
        ::core::marker::Copy,
        ::core::clone::Clone,
        ::core::cmp::PartialEq,
        ::core::cmp::Eq,
        ::core::fmt::Debug,
        ::strict_encoding_derive::StrictEncode,
        ::strict_encoding_derive::StrictDecode,
        ::strict_encoding_derive::StrictSerialize,
        ::strict_encoding_derive::StrictDeserialize
    )]
    #[strict_type(crate = custom_se, tags = repr, max_len = HYGIENIC_MAX)]
    #[repr(u8)]
    pub enum HygienicPrim {
        First = 1,
        Second = 2,
    }

    #[derive(
        ::core::clone::Clone,
        ::core::cmp::PartialEq,
        ::core::cmp::Eq,
        ::core::fmt::Debug,
        ::strict_encoding_derive::StrictEncode,
        ::strict_encoding_derive::StrictDecode,
        ::strict_encoding_derive::StrictSerialize,
        ::strict_encoding_derive::StrictDeserialize
    )]
    #[strict_type(crate = custom_se, tags = custom, max_len = self::HYGIENIC_MAX)]
    pub enum HygienicUnion {
        #[strict_type(tag = 0x01)]
        Unit,
        #[strict_type(tag = 0x02)]
        Tuple(u8, #[strict_type(skip)] u32),
        #[strict_type(tag = 0x03)]
        Struct {
            x: u16,
            #[strict_type(skip)]
            y: u8,
        },
    }
}

#[test]
fn no_implicit_prelude_and_custom_crate_path_roundtrip() -> common::Result {
    use no_prelude_hygiene::{HygienicPrim, HygienicStruct, HygienicUnion};

    let s = HygienicStruct {
        a: 0x55,
        skipped: 0,
    };
    test_encoding_roundtrip::<_, 8>(&s, [0x55])?;
    let s_bytes = s.to_strict_serialized().unwrap();
    assert_eq!(HygienicStruct::from_strict_serialized(s_bytes).unwrap(), s);

    test_encoding_roundtrip::<_, 8>(&HygienicPrim::Second, [2])?;
    let p_bytes = HygienicPrim::Second.to_strict_serialized().unwrap();
    assert_eq!(HygienicPrim::from_strict_serialized(p_bytes).unwrap(), HygienicPrim::Second);

    test_encoding_roundtrip::<_, 8>(&HygienicUnion::Tuple(9, 0), [0x02, 9])?;
    test_encoding_roundtrip::<_, 8>(&HygienicUnion::Struct { x: 0x0102, y: 0 }, [
        0x03, 0x02, 0x01,
    ])?;
    let u_val = HygienicUnion::Struct { x: 0x0102, y: 0 };
    let u_bytes = u_val.to_strict_serialized().unwrap();
    assert_eq!(HygienicUnion::from_strict_serialized(u_bytes).unwrap(), u_val);

    Ok(())
}

#[test]
fn trait_level_max_len_enforcement_and_generic_roundtrip() {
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
    #[strict_encoding(max_len = 4)]
    struct CappedBlob(Confined<Vec<u8>, 0, 16>);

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
    #[strict_type(max_len = N)]
    struct FixedChunk<const N: usize>([u8; N]);

    fn roundtrip_generic<T: StrictDeserialize + PartialEq + std::fmt::Debug>(
        val: &T,
    ) -> SerializedBytes<T> {
        let raw = val.to_strict_serialized().unwrap();
        assert_eq!(val.strict_serialized_len().unwrap(), raw.len());
        let decoded = T::from_strict_serialized(raw.clone()).unwrap();
        assert_eq!(&decoded, val);
        raw
    }

    const CAPPED_MAX: usize = <CappedBlob as StrictSerialize>::MaxLen::MAX_LEN;
    assert_eq!(CAPPED_MAX, 4);
    assert_eq!(<CappedBlob as StrictSerialize>::MaxLen::MAX, 4);

    let ok_blob = CappedBlob(Confined::try_from(vec![0xAA, 0xBB, 0xCC]).unwrap());
    let raw = roundtrip_generic(&ok_blob);
    assert_eq!(raw.as_slice(), &[3, 0xAA, 0xBB, 0xCC]);

    // 4-byte payload + 1-byte length prefix = 5 bytes > max_len (4)
    let oversize_blob = CappedBlob(Confined::try_from(vec![1, 2, 3, 4]).unwrap());
    assert!(matches!(
        oversize_blob.to_strict_serialized(),
        Err(SerializeError::Confinement(amplify::confined::Error::Oversize { max_len: 4, .. }))
    ));
    assert!(matches!(
        oversize_blob.strict_serialized_len(),
        Err(SerializeError::Confinement(amplify::confined::Error::Oversize { max_len: 4, .. }))
    ));

    let chunk = FixedChunk([9u8, 8, 7]);
    let chunk_raw = roundtrip_generic(&chunk);
    assert_eq!(chunk_raw.as_slice(), &[9, 8, 7]);

    // Trailing byte detection through trait-level bound
    let trailing = Confined::<Vec<u8>, 0, 4>::try_from(vec![1, 0xAA, 0xFF]).unwrap();
    assert_eq!(
        CappedBlob::from_strict_serialized(trailing),
        Err(DeserializeError::DataNotEntirelyConsumed)
    );
}
