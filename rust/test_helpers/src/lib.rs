// Library providing testing helpers for strict encoding.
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

// Coding conventions
#![recursion_limit = "256"]
#![forbid(unsafe_code)]
#![deny(dead_code, missing_docs, warnings)]

//! Helper functions for verifying strict-encoded data roundtrips and test vectors.
//!
//! # Testing structures, tuples, enums, and unions
//!
//! - If you have an object whose encoding you would like to verify, use
//!   [`test_object_encoding_roundtrip`].
//! - If you have a serialized byte vector representing a value, use
//!   [`test_vec_decoding_roundtrip`].
//! - If you have both an object and an independent serialized test vector, use
//!   [`test_encoding_roundtrip`].
//!
//! # Example
//!
//! ```
//! use amplify::confined::Confined;
//! use strict_encoding::{StrictDecode, StrictEncode};
//! use strict_encoding_test::*;
//!
//! #[derive(Clone, PartialEq, Eq, Debug, StrictEncode, StrictDecode)]
//! struct Data(Confined<Vec<u8>, 0, 255>);
//!
//! let data1 = Data(Confined::try_from(vec![0x01, 0x02]).unwrap());
//! test_encoding_roundtrip::<Data, 256>(&data1, [0x02, 0x01, 0x02]).unwrap();
//!
//! let data2 = Data(Confined::try_from(vec![0xff]).unwrap());
//! test_encoding_roundtrip::<Data, 256>(&data2, [0x01, 0xff]).unwrap();
//! ```

#[macro_use]
extern crate amplify;

use std::fmt::Debug;
use std::io;

use strict_encoding::{
    DecodeError, IoError, StrictDecode, StrictEncode, StrictReader, StrictWriter,
};

/// Failures occurring during strict encoding roundtrip tests.
///
/// NB: These errors are specific to testing and should not be used in production code.
#[derive(Clone, PartialEq, Eq, Debug, Display, Error, From)]
pub enum DataEncodingTestFailure<T>
where T: StrictEncode + StrictDecode + PartialEq + Debug + Clone
{
    /// Failure during encoding object
    #[display("Failure during encoding: {0:?}")]
    #[from]
    #[from(io::Error)]
    EncoderFailure(#[doc = "Encoder error"] IoError),

    /// Failure during decoding binary representation
    #[display(
        "Failure during decoding: `{0:?}`
        \tByte representation: {1:02x?}"
    )]
    DecoderFailure(
        #[doc = "Decoder error"] DecodeError,
        #[doc = "Byte string which failed to decode"] Vec<u8>,
    ),

    /// Test case failure representing mismatch between object produced
    /// by decoding from the originally encoded object
    #[display(
        "Roundtrip encoding of `{original:x?}` produced different object `{transcoded:02x?}`"
    )]
    TranscodedObjectDiffersFromOriginal {
        /// Original value, which was encoded
        original: T,
        /// The value resulting from decoding encoded `original` value
        transcoded: T,
    },

    /// Test case failure representing mismatch between original test vector
    /// and serialization of the object decoded from that test vector
    #[display(
        "Serialization of the object `{object:02x?}` decoded from a test vector results in a \
         different byte string:
        \tOriginal: {original:02x?}
        \tSerialization: {transcoded:02x?}
        "
    )]
    TranscodedVecDiffersFromOriginal {
        /// Original test vector, which was decoded
        original: Vec<u8>,
        /// Byte string produced by encoding object, decoded from the test
        /// vector
        transcoded: Vec<u8>,
        /// Object decoded from the test vector
        object: T,
    },
}

/// Test helper performing encode-decode roundtrip for a provided object. Object
/// type must implement `PartialEq + Clone + Debug`.
///
/// # Returns
///
/// If successful, returns the encoded byte vector representing the object; otherwise returns
/// [`DataEncodingTestFailure`].
///
/// # Example
///
/// ```
/// use amplify::confined::Confined;
/// use strict_encoding::{StrictDecode, StrictEncode};
/// use strict_encoding_test::test_object_encoding_roundtrip;
///
/// #[derive(Clone, PartialEq, Eq, Debug, StrictEncode, StrictDecode)]
/// struct Data(Confined<Vec<u8>, 0, 255>);
///
/// let data = Data(Confined::try_from(vec![0x01, 0x02]).unwrap());
/// assert_eq!(test_object_encoding_roundtrip::<_, 256>(&data).unwrap(), vec![0x02, 0x01, 0x02]);
/// ```
#[inline]
pub fn test_object_encoding_roundtrip<T, const MAX: usize>(
    object: &T,
) -> Result<Vec<u8>, DataEncodingTestFailure<T>>
where T: StrictEncode + StrictDecode + PartialEq + Clone + Debug {
    let ast_data = StrictWriter::in_memory::<MAX>();
    let encoded_object = object.strict_encode(ast_data)?.unbox().release();
    let mut reader = StrictReader::in_memory::<MAX>(&encoded_object);
    let decoded_object = T::strict_decode(&mut reader)
        .map_err(|e| DataEncodingTestFailure::DecoderFailure(e, encoded_object.clone()))?;
    if !reader.into_cursor().is_eof() {
        return Err(DataEncodingTestFailure::DecoderFailure(
            DecodeError::DataIntegrityError(
                "data are not entirely consumed during strict deserialize operation",
            ),
            encoded_object,
        ));
    }
    if &decoded_object != object {
        return Err(DataEncodingTestFailure::TranscodedObjectDiffersFromOriginal {
            original: object.clone(),
            transcoded: decoded_object,
        });
    }
    Ok(encoded_object)
}

/// Test helper performing decode-encode roundtrip for a provided test vector
/// byte slice.
///
/// # Returns
///
/// If successful, returns the decoded object; otherwise returns [`DataEncodingTestFailure`].
///
/// # Example
///
/// ```
/// use amplify::confined::Confined;
/// use strict_encoding::{StrictDecode, StrictEncode};
/// use strict_encoding_test::test_vec_decoding_roundtrip;
///
/// #[derive(Clone, PartialEq, Eq, Debug, StrictEncode, StrictDecode)]
/// struct Data(Confined<Vec<u8>, 0, 255>);
///
/// let expected = Data(Confined::try_from(vec![0x01, 0x02]).unwrap());
/// assert_eq!(test_vec_decoding_roundtrip::<Data, 256>([0x02, 0x01, 0x02]), Ok(expected));
/// ```
pub fn test_vec_decoding_roundtrip<T, const MAX: usize>(
    test_vec: impl AsRef<[u8]>,
) -> Result<T, DataEncodingTestFailure<T>>
where T: StrictEncode + StrictDecode + PartialEq + Clone + Debug {
    let raw = test_vec.as_ref();
    let mut reader = StrictReader::in_memory::<MAX>(raw);
    let decoded_object = T::strict_decode(&mut reader)
        .map_err(|e| DataEncodingTestFailure::DecoderFailure(e, raw.to_vec()))?;
    if !reader.into_cursor().is_eof() {
        return Err(DataEncodingTestFailure::DecoderFailure(
            DecodeError::DataIntegrityError(
                "data are not entirely consumed during strict deserialize operation",
            ),
            raw.to_vec(),
        ));
    }
    let encoded_object = test_object_encoding_roundtrip::<T, MAX>(&decoded_object)?;
    if raw != encoded_object.as_slice() {
        return Err(DataEncodingTestFailure::TranscodedVecDiffersFromOriginal {
            original: raw.to_vec(),
            transcoded: encoded_object,
            object: decoded_object,
        });
    }
    Ok(decoded_object)
}

/// Test helper performing double decode-encode roundtrip for an object
/// and a matching binary encoding test vector.
///
/// # Example
///
/// ```
/// use amplify::confined::Confined;
/// use strict_encoding::{StrictDecode, StrictEncode};
/// use strict_encoding_test::test_encoding_roundtrip;
///
/// #[derive(Clone, PartialEq, Eq, Debug, StrictEncode, StrictDecode)]
/// struct Data(Confined<Vec<u8>, 0, 255>);
///
/// let data = Data(Confined::try_from(vec![0x01, 0x02]).unwrap());
/// test_encoding_roundtrip::<Data, 256>(&data, [0x02, 0x01, 0x02]).unwrap();
/// ```
pub fn test_encoding_roundtrip<T, const MAX: usize>(
    object: &T,
    test_vec: impl AsRef<[u8]>,
) -> Result<(), DataEncodingTestFailure<T>>
where
    T: StrictEncode + StrictDecode + PartialEq + Clone + Debug,
{
    let decoded_object = test_vec_decoding_roundtrip::<T, MAX>(test_vec)?;
    if object != &decoded_object {
        return Err(DataEncodingTestFailure::TranscodedObjectDiffersFromOriginal {
            original: object.clone(),
            transcoded: decoded_object,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use amplify::confined::Confined;

    use super::*;

    #[derive(Clone, PartialEq, Eq, Debug, StrictEncode, StrictDecode)]
    struct Sample {
        id: u16,
        payload: Confined<Vec<u8>, 0, 16>,
        #[strict_type(skip)]
        transient: u8,
    }

    #[test]
    fn helpers_detect_success_and_failures() {
        let valid = Sample {
            id: 0x0102,
            payload: Confined::try_from(vec![0xAA, 0xBB]).unwrap(),
            transient: 0,
        };
        test_encoding_roundtrip::<Sample, 64>(&valid, [0x02, 0x01, 0x02, 0xAA, 0xBB]).unwrap();

        // Trailing byte must fail with DecoderFailure
        let trailing =
            test_vec_decoding_roundtrip::<Sample, 64>([0x02, 0x01, 0x02, 0xAA, 0xBB, 0xFF]);
        assert!(matches!(trailing, Err(DataEncodingTestFailure::DecoderFailure(_, _))));

        // Non-default skipped field causes decoded value to differ from original
        let with_transient = Sample {
            transient: 42,
            ..valid
        };
        let mismatch = test_object_encoding_roundtrip::<Sample, 64>(&with_transient);
        assert!(matches!(
            mismatch,
            Err(DataEncodingTestFailure::TranscodedObjectDiffersFromOriginal { .. })
        ));
    }
}
