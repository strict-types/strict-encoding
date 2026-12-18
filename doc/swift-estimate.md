# Swift Implementation Estimate for `strict-encoding`

## Executive Summary

In the current Rust workspace (`strict_encoding` `3.0.0-beta.1`), roughly **60–65% of the architectural surface** (`StrictType`, `StrictDumb`, `DefineUnion`/`DefineStruct`/`DefineTuple`, `register_*` hooks, `SplitParent`/`Remnant`, and ~2,000 lines of character-enum boilerplate in `rust/src/stl.rs`) exists solely to support downstream `strict_types` schema/AST introspection rather than binary serialization.

When scoped strictly to **byte-for-byte wire compatibility and deterministic validation** matching Rust, **Swift** requires slightly more foundational plumbing than Zig or Go because Swift lacks non-power-of-two/wide integers (`U24`..`U1024`), lacks compile-time structural reflection without `swift-syntax` macros, and has `String`/`Set`/`Dictionary` semantics in its standard library that actively break byte-level determinism if used naively:

- **Core Swift Library (Zero Dependencies)**: ~1,400–1,950 LOC production + ~600–800 LOC tests (**11–14 days / ~2.5–3 engineer-weeks**)
- **Optional `StrictEncodingMacros` Target (`@StrictCodable`)**: +500–750 LOC production + ~250–350 LOC tests (**+4–6 days / ~1 week**), introduce *only* if downstream schemas have dozens of domain types
- **Shared Cross-Language Conformance Suite**: +1.5–2 days

*(Estimates assume 1 senior engineer familiar with binary protocols and Swift.)*

---

## What Rust Compatibility Actually Requires (and What Can Be Dropped)

> **Note on "ABI-compatible"**: `strict_encoding` is a platform-independent wire serialization specification (`LNPBP-7`), not an in-memory C struct layout. A native Swift implementation is small enough that FFI-wrapping Rust is counterproductive for general types—marshalling arbitrary structs/tagged unions across a C ABI requires mirroring or serializing every type anyway—though a tiny Rust C-ABI `staticlib` is ideal for differential fuzzing.

### Mandatory Wire & Determinism Rules (Must Match Rust 100%)

1. **Primitives (`rust/src/embedded.rs`, `rust/src/stl.rs`)**:
   - `Void` (`()`): **0 bytes**.
   - `Bool`: **1 byte** (`0x00` or `0x01`; `0x02..=0xFF` must fail with `EnumTagNotKnown`).
   - Sub-byte integers (`U1`..`U7`): encoded as `StrictEnum` -> **1 byte `UInt8`** (not bit-packed), rejecting values `>= (1 << bits)`.
   - Fixed-width integers: exact little-endian two's-complement bytes for `u8`, `u16`, `u24`, `u32`, `u40`, `u48`, `u56`, `u64`, `u128`, `u256`, `u512`, `u1024` and `i8`, `i16`, `i32`, `i64`, `i128`, `i256`, `i512`, `i1024` (plus `i24`/`i40`/`i48`/`i56` if reserved `Primitive` parity is desired). **Floating-point types (`Float`, `Double`) must not conform** (omitted in `embedded.rs` due to non-canonical `NaN` / `-0.0` bit patterns).
   - Non-zero naturals (`NonZero<T>`): identical LE bytes on encode; **must reject `0` on decode** (`ZeroNatural`).
2. **Zero-Prefix Composite Types (`rust/src/writer.rs`, `rust/src/reader.rs`)**:
   - Tuples, newtypes, named structs, and fixed-size arrays (`FixedArray<Element, Count>`, `LEN <= 65535`) emit **0 framing/length bytes**—elements/fields are concatenated strictly in declaration order.
3. **Enums & Tagged Unions (`rust/src/derive/`)**:
   - Primitive enums (`StrictEnum`): **1-byte `UInt8` tag**; unknown tags fail on decode (`EnumTagNotKnown`).
   - Sum types / associated-value enums (`StrictUnion`, including `Optional<T>` as `0x00 = .none`, `0x01 = .some(T)`): **1-byte `UInt8` tag** (`repr`, declaration `order`, or `custom` per-variant tag) followed immediately by the variant's fields; unknown tags fail (`UnionTagNotKnown`).
4. **Type-Confined Variable-Length Collections & Strings (`rust/src/traits.rs`)**:
   - Unconfined `Array`/`String`/`Set`/`Dictionary` cannot be encoded; every variable-length type carries static bounds `MIN_LEN..=MAX_LEN`.
   - **Length-prefix integer width is statically chosen from `MAX_LEN`** (`WriteRaw::write_raw_len` / `ReadRaw::read_raw_len`):
     - `MAX_LEN <= 0xFF` -> `1` byte (`u8` LE)
     - `MAX_LEN <= 0xFFFF` -> `2` bytes (`u16` LE)
     - `MAX_LEN <= 0xFFFFFF` -> `3` bytes (`u24` LE)
     - `MAX_LEN <= 0xFFFFFFFF` -> `4` bytes (`u32` LE)
     - `MAX_LEN <= u64::MAX` -> `8` bytes (`u64` LE)
   - **Decode confinement & DoS protection**: Stream-level `StrictReader` tracks total `MAX` bytes and checks `len <= remaining` *before* allocating buffers (`oversize`), then validates `MIN_LEN <= len <= MAX_LEN`. Top-level `strictDeserialize` rejects any trailing unconsumed bytes (`dataNotEntirelyConsumed`).
5. **Deterministic Canonical Ordering for Sets & Maps (`rust/src/embedded.rs` lines 536–607)**:
   - `ConfinedSet` and `ConfinedMap` write elements sorted by **Rust's logical `Ord` on `T` / `K`** (not raw byte order—e.g., signed `-1 < 0`, little-endian `u16` `1 < 256`, structs/enums ordered lexicographically by fields/tags).
   - On decode, elements must arrive in **strictly ascending canonical order**: `last > current` -> `brokenSetOrder`/`brokenMapOrder`, `last == current` -> `repeatedSetValue`/`repeatedMapValue`.
6. **Restricted Strings (`RString<C1, C, Bounds>`)**:
   - Length-prefixed ASCII bytes validated against `C1` (first byte) and `C` (remaining bytes) character sets (`AlphaLodash`, `AlphaNumLodash`, `HexDec*`, `AsciiPrintable`, etc.).

### Secondary Machinery to Omit

- `StrictType`, `LibName`/`TypeName`/`FieldName`/`VariantName` trait metadata, and `TypeInfo`.
- `StrictDumb` (in Rust, `StrictDumb` exists to let `strict_types` synthesize dummy AST values and to pre-fill `[T::strict_dumb(); LEN]` before overwriting; Swift can initialize fixed arrays via `init` / `UnsafeMutableBufferPointer` without dummy constructors).
- `DefineUnion`/`DefineStruct`/`DefineTuple`, `register_*`, and `SplitParent`/`Remnant` writer-splitting traits.
- The ~2,000 lines of character-by-character `#[repr(u8)]` enum variants in `rust/src/stl.rs` (replaceable by compact 256-bit ASCII lookup masks, which are 100% wire-identical).

---

## Swift Architecture & Why `Foundation.Codable` Must Be Avoided

Do **not** build Swift `strict-encoding` on top of Swift's `Foundation.Codable` (`Encoder` / `Decoder`):
- `Codable` erases type-level `MAX_LEN` bounds (making 1/2/3/4/8-byte length-prefix selection impossible).
- `Codable` encodes `Set`/`Dictionary` in **randomized per-process hash order**.
- `Codable` encodes `Optional.none` by omitting keys rather than emitting `0x00`.
- `Codable` synthesizes keyed string dictionaries for enums with associated values.

Instead, define dedicated protocols (`StrictEncodable`, `StrictDecodable`, `StrictComparable`) operating directly on value-type `StrictWriter` and `StrictReader` cursors over `[UInt8]` / `UnsafeRawBufferPointer` (zero `Foundation` requirement in core):

```swift
public protocol StrictEncodable {
    func strictEncode(to writer: inout StrictWriter) throws(StrictEncodeError)
}
public protocol StrictDecodable {
    init(strictDecoding reader: inout StrictReader) throws(StrictDecodeError)
}
public typealias StrictCodable = StrictEncodable & StrictDecodable

// Portable type-level MIN..MAX confinement across Swift 5.10 / 6.x:
public protocol ConfinementBounds {
    static var minLen: UInt64 { get }
    static var maxLen: UInt64 { get }
}
public struct ConfinedArray<Element, Bounds: ConfinementBounds>: StrictCodable { ... }
```

---

## Critical Swift-Specific Determinism Landmines

1. **Swift `String` length & comparison vs. Rust UTF-8 semantics**:
   - In Swift, `string.count` counts **extended grapheme clusters** (`"👨‍👩‍👧‍👦".count == 1`, `"👨‍👩‍👧‍👦".utf8.count == 25`), whereas Rust's `Confined<String, MIN, MAX>` confines **UTF-8 byte length**. `ConfinedString` must check and prefix `string.utf8.count`.
   - Even more subtly, Swift's `String.==` and `String.<` perform **Unicode canonical equivalence** (`"\u{00E9}" == "e\u{0301}"`), whereas Rust's `BTreeSet<Confined<String>>` compares UTF-8 bytes/scalars lexicographically. Using `Swift.Set` or `String.<` will reject valid Rust sets/maps (`BrokenSetOrder` / `RepeatedSetValue`). Swift must define `StrictComparable` using `a.utf8.lexicographicallyPrecedes(b.utf8)`.
2. **Swift `Set` and `Dictionary` non-determinism**:
   - `ConfinedSet<Element: StrictComparable, Bounds>` and `ConfinedMap<Key: StrictComparable, Value, Bounds>` must be backed by canonically sorted `ContiguousArray` storage (verifying `StrictComparable` strict monotonicity in $O(1)$ per element during decode), never `Swift.Set` / `Swift.Dictionary` iteration order.
3. **Missing non-power-of-two & wide integers (`U1..U7`, `U24..U56`, `U256..U1024`, `I24..I1024`)**:
   - Swift 6 provides `UInt8`..`UInt128` and `Int8`..`Int128`, but `U1`..`U7`, `U24`/`U40`/`U48`/`U56`, `I24`/`I40`/`I48`/`I56` (with two's-complement sign extension), `U256`/`U512`/`U1024`, `I256`/`I512`/`I1024`, and `NonZero<T>` must be written as custom value structs. Because only encoding, decoding, equality, and `StrictComparable` ordering are required (not full big-integer division/multiplication), wide integers only need fixed LE `UInt64` limbs (`4`, `8`, or `16` words) with MSB-to-LSB comparison.
4. **Fixed-size arrays `[T; LEN]` & Tuples**:
   - Provide `FixedArray<Element, Count: FixedLengthBounds>` (plus ergonomic aliases like `ByteArray32` and conditional conformance for Swift 6.2 `InlineArray<let count: Int, Element>`) that encodes `Count.length` items with **no length prefix**.
   - Use Swift 5.9+ parameter packs (`repeat each T`) to provide generic tuple encode/decode helpers without arity boilerplate.

---

## When to Introduce a Swift Macro (`@StrictCodable`)

Unlike Zig, Swift has **no zero-cost compile-time reflection** (`Mirror` is runtime-only and cannot construct values on decode).

- **Phase 1 — Core Only (Recommended Start)**: Skip macros completely. Keep `StrictEncoding` zero-dependency with fast builds. Manual `strictEncode` / `init(strictDecoding:)` takes ~6–10 lines per struct/enum and is ideal if you have `<30` protocol types.
- **Phase 2 — Optional `StrictEncodingMacros` Target (Conditional)**: Introduce an attached `@StrictCodable` `swift-syntax` macro **if and only if** downstream Swift consumers define dozens of structs and tagged unions where hand-written field order or variant tags risk drifting from Rust. Even then, generate *only* `strictEncode`, `init(strictDecoding:)`, and `StrictComparable` (supporting `tags: .repr | .order | .custom` and `@StrictTag(u8)`), omitting all `StrictType`/`StrictDumb` introspection traits. Keeping it in a separate SwiftPM product ensures consumers who don't need macros don't pay the `swift-syntax` build-time penalty (~15–30s clean build).

---

## Swift Effort & LOC Breakdown

| Component | Est. LOC | Effort |
|---|---|---|
| Core protocols (`StrictCodable`, `StrictComparable`), `StrictReader`/`StrictWriter`, `ConfinementBounds`, errors, full-consumption check | ~400 | 2–2.5 days |
| Primitives (`Bool`, `UInt8..UInt128`, `Int8..Int128`, `U1..U7`, `U24..U56`, `I24..I56`, limb-based `U256..U1024` & `I256..I1024`, `NonZero<T>`) | ~550 | 2.5–3.5 days |
| `FixedArray`, parameter-pack tuples, `Optional`, `ConfinedArray`, `ConfinedSet`/`ConfinedMap` (sorted), `ConfinedString` (UTF-8), `RString` + `stl` charsets | ~750 | 3.5–5 days |
| XCTest / Swift Testing suite + Rust conformance vector runner & FFI fuzz check | ~700 | 2.5–3.5 days |
| **Subtotal — Swift Core (Zero Dependencies)** | **~1,700 prod + ~700 test** | **11–14 days (~2.5–3 weeks)** |
| *(Optional)* `StrictEncodingMacros` (`@StrictCodable` / `@StrictTag` via `swift-syntax`, no schema introspection) | +600 prod + 300 test | +4–6 days (~1 week) |

---

## Cross-Language Verification Strategy (~1.5–2 Days Shared)

1. **Rust Golden Test Vector Generator (`conformance/`)**: Add a small Rust binary/test in this workspace that outputs canonical hex fixtures (and expected `DecodeError` variants for malformed inputs) covering primitive boundaries, all 5 length-prefix width transitions, confinement failures, `BTreeSet`/`BTreeMap` canonical order edge cases (including `"\u{00E9}"` vs `"e\u{0301}"`), sparse enums, associated-value unions, nested fixed arrays, and `RString` charset violations.
2. **Differential Fuzzing via C ABI**: Swift has zero-ceremony C ABI interop; a ~100-line Rust `staticlib` exposing `rust_roundtrip_<type>(ptr, len)` allows `libFuzzer` in CI to assert `rust_decode(bytes) == swift_decode(bytes)` across millions of mutated inputs.
