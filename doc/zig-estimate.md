# Zig Implementation Estimate for `strict-encoding`

## Executive Summary

In the current Rust workspace (`strict_encoding` `3.0.0-beta.1`), roughly **60–65% of the architectural surface** (`StrictType`, `StrictDumb`, `DefineUnion`/`DefineStruct`/`DefineTuple`, `register_*` hooks, `SplitParent`/`Remnant`, and ~2,000 lines of character-enum boilerplate in `rust/src/stl.rs`) exists solely to support downstream `strict_types` schema/AST introspection rather than binary serialization.

When scoped strictly to **byte-for-byte wire compatibility and deterministic validation** matching Rust, **Zig** is an exceptionally natural fit:

- **Production Code**: ~1,100–1,500 LOC (recommended target: ~1,300 LOC)
- **Test Code**: ~500–700 LOC
- **External Dependencies**: **0** (`std` only, freestanding-ready)
- **Metaprogramming Needed**: Built-in `comptime` `@typeInfo` (zero-dependency, directly serves determinism)
- **Estimated Effort**: **9–12 days (~2–2.5 engineer-weeks)** *(plus 1.5–2 days shared for the Rust conformance vector generator & C-ABI differential fuzzing harness)*

*(Estimates assume 1 senior engineer familiar with binary protocols and Zig.)*

---

## What Rust Compatibility Actually Requires (and What Can Be Dropped)

> **Note on "ABI-compatible"**: `strict_encoding` is a platform-independent wire serialization specification (`LNPBP-7`), not an in-memory C struct layout. A native Zig implementation is small enough that FFI-wrapping Rust is counterproductive for general types—marshalling arbitrary structs/tagged unions across a C ABI requires mirroring or serializing every type anyway—though a tiny Rust C-ABI `staticlib` is ideal for differential fuzzing.

### Mandatory Wire & Determinism Rules (Must Match Rust 100%)

1. **Primitives (`rust/src/embedded.rs`, `rust/src/stl.rs`)**:
   - `void` (`()`): **0 bytes**.
   - `bool`: **1 byte** (`0x00` or `0x01`; `0x02..=0xFF` must fail with `EnumTagNotKnown`).
   - Sub-byte integers (`u1`..`u7` / `U1`..`U7`): encoded as `StrictEnum` -> **1 byte `u8`** (not bit-packed), rejecting values `>= (1 << bits)`.
   - Fixed-width integers: exact little-endian two's-complement bytes for `u8`, `u16`, `u24`, `u32`, `u40`, `u48`, `u56`, `u64`, `u128`, `u256`, `u512`, `u1024` and `i8`, `i16`, `i32`, `i64`, `i128`, `i256`, `i512`, `i1024` (plus `i24`/`i40`/`i48`/`i56` if reserved `Primitive` parity is desired). **Floating-point types must be rejected** (omitted in `embedded.rs` due to non-canonical `NaN` / `-0.0` bit patterns).
   - Non-zero naturals (`NonZeroU8`..`NonZeroU128`): identical LE bytes on encode; **must reject `0` on decode** (`ZeroNatural`).
2. **Zero-Prefix Composite Types (`rust/src/writer.rs`, `rust/src/reader.rs`)**:
   - Tuples, newtypes, named structs, and fixed-size arrays `[N]T` (`N <= 65535`) emit **0 framing/length bytes**—elements/fields are concatenated strictly in declaration order.
3. **Enums & Tagged Unions (`rust/src/derive/`)**:
   - Primitive enums (`enum(u8)`): **1-byte `u8` tag**; unknown tags fail on decode (`EnumTagNotKnown`).
   - Sum types / associated-value unions (`union(enum)`, including `?T` as `0x00 = null`, `0x01 = T`): **1-byte `u8` tag** (`repr`, declaration `order`, or `custom` per-variant tag) followed immediately by the variant's fields; unknown tags fail (`UnionTagNotKnown`).
4. **Type-Confined Variable-Length Collections & Strings (`rust/src/traits.rs`)**:
   - Unconfined slices/strings/maps cannot be encoded; every variable-length type carries static bounds `MIN_LEN..=MAX_LEN`.
   - **Length-prefix integer width is statically chosen from `MAX_LEN`** (`WriteRaw::write_raw_len` / `ReadRaw::read_raw_len`):
     - `MAX_LEN <= 0xFF` -> `1` byte (`u8` LE)
     - `MAX_LEN <= 0xFFFF` -> `2` bytes (`u16` LE)
     - `MAX_LEN <= 0xFFFFFF` -> `3` bytes (`u24` LE)
     - `MAX_LEN <= 0xFFFFFFFF` -> `4` bytes (`u32` LE)
     - `MAX_LEN <= u64::MAX` -> `8` bytes (`u64` LE)
   - **Decode confinement & DoS protection**: Stream-level `ConfinedReader` tracks total `MAX` bytes and checks `len <= remaining()` *before* allocating buffers (`Oversize`), then validates `MIN_LEN <= len <= MAX_LEN`. Top-level `strictDeserialize` rejects any trailing unconsumed bytes (`DataNotEntirelyConsumed`).
5. **Deterministic Canonical Ordering for Sets & Maps (`rust/src/embedded.rs` lines 536–607)**:
   - `ConfinedSet` and `ConfinedMap` write elements sorted by **Rust's logical `Ord` on `T` / `K`** (not raw byte order—e.g., signed `-1 < 0`, little-endian `u16` `1 < 256`, structs/enums ordered lexicographically by fields/tags).
   - On decode, elements must arrive in **strictly ascending canonical order**: `last > current` -> `BrokenSetOrder`/`BrokenMapOrder`, `last == current` -> `RepeatedSetValue`/`RepeatedMapValue`.
6. **Restricted Strings (`RString<C1, C, MIN, MAX>`)**:
   - Length-prefixed ASCII bytes validated against `C1` (first byte) and `C` (remaining bytes) character sets (`AlphaLodash`, `AlphaNumLodash`, `HexDec*`, `AsciiPrintable`, etc.).

### Secondary Machinery to Omit

- `StrictType`, `LibName`/`TypeName`/`FieldName`/`VariantName` trait metadata, and `TypeInfo`.
- `StrictDumb` (in Rust, `StrictDumb` exists to let `strict_types` synthesize dummy AST values and to pre-fill `[T::strict_dumb(); LEN]` before overwriting; Zig can initialize fixed arrays in-place during decoding without dummy constructors).
- `DefineUnion`/`DefineStruct`/`DefineTuple`, `register_*`, and `SplitParent`/`Remnant` writer-splitting traits.
- The ~2,000 lines of character-by-character `#[repr(u8)]` enum variants in `rust/src/stl.rs` (replaceable by compact 256-bit ASCII lookup masks, which are 100% wire-identical).

---

## Zig Architecture & Why `comptime` Reflection Serves the Primary Goal

Zig does not have Rust-style proc-macros; instead, `@typeInfo(T)` runs directly in the compiler at `comptime` with zero external dependencies. Using a ~250-line `@typeInfo` dispatcher in Zig **directly serves deterministic encoding**: it guarantees struct/tuple fields are always encoded and decoded in exact declaration order, enforces `enum(u8)` / `union(enum)` tag exhaustiveness, and rejects unconfined slices or floats at compile time.

```zig
// Sketch of Zig type-level confinement & comptime dispatch
pub fn ConfinedSlice(comptime T: type, comptime min_len: u64, comptime max_len: u64) type { ... }
pub fn ConfinedSet(comptime T: type, comptime min_len: u64, comptime max_len: u64) type { ... }
pub fn ConfinedMap(comptime K: type, comptime V: type, comptime min_len: u64, comptime max_len: u64) type { ... }
pub fn NonZero(comptime UInt: type) type { ... } // N8, N16, N24, N32, N48, N64, N128
```

---

## Zig-Specific Pitfalls to Watch Out For

1. **In-memory padding on odd-byte integers (`u24`, `u40`, `u48`, `u56`, `i24`, etc.)**:
   - Zig supports `u24`, `u40`, `u48`, `u56`, `u256`, `u512`, `u1024` natively, **but `@sizeOf(u24)` is `4` in memory** (padded to power-of-two alignment), whereas the wire size is `@divExact(bits, 8) == 3` bytes. Never use `std.mem.asBytes` directly; always serialize/deserialize exact `bits / 8` little-endian bytes.
2. **Sub-byte integers (`u1`..`u7`)**:
   - Must branch in `@typeInfo(T).int`: `bits` in `1..=7` (`.unsigned`) encodes as a 1-byte `u8` and rejects `byte >= (@as(u8, 1) << bits)` with `error.EnumTagNotKnown` (matching `stl::U1..U7`).
3. **Compile-time rejection of raw slices & floats**:
   - `@typeInfo` for `.pointer` (`[]const u8`, `[]T`) and `.float` (`f32`, `f64`) must hit `@compileError(...)` directing callers to `ConfinedSlice` / `ConfinedUtf8` and integer fixed-point types.
4. **Canonical ordering (`strictOrder(T, a, b)`) for `ConfinedSet` / `ConfinedMap`**:
   - Back `ConfinedSet` and `ConfinedMap` with sorted slices (`[]T` / `[]Entry(K, V)`). Implement recursive `comptime`-generated `strictOrder` matching Rust's `Ord` (value comparison for signed/unsigned integers, lexicographical element comparison for arrays/slices/UTF-8 strings, declaration/tag comparison for structs/unions).
5. **Partial-decode cleanup**:
   - Decoding variable-length nested collections takes a `std.mem.Allocator` (works seamlessly with `FixedBufferAllocator` or `ArenaAllocator` on embedded targets); include a `comptime`-generated `errdefer` deinitializer so OOM or malformed trailing bytes never leak memory.
6. **Zig `std.Io` churn**:
   - Keep `ReadRaw` / `WriteRaw` over a minimal 2-method interface (`readExact(buf: []u8)` / `writeAll(buf: []const u8)`) so upgrades across Zig `0.13` / `0.14` / `0.15` `std.Io` changes require touching `<30` lines of adapter code.

---

## Zig Effort & LOC Breakdown

| Component | Est. LOC | Effort |
|---|---|---|
| `ConfinedReader` / `ConfinedWriter`, `WriteCounter`, `MAX_LEN` prefix codec, error sets, full-consumption `deserialize` | ~300 | 1.5–2 days |
| Primitives (`void`, `bool`, `u1..u7`, `u8..u1024`, `i8..i1024` exact-byte LE, `NonZero(T)`) | ~220 | 1–1.5 days |
| `comptime` `@typeInfo` encoder/decoder (structs, tuples, `[N]T`, `?T`, `enum(u8)`, `union(enum)`, custom hook, `deinit`) | ~300 | 2–3 days |
| `ConfinedSlice`, `ConfinedUtf8`, `ConfinedAscii`, `RString` + 256-bit `stl` charsets, `ConfinedSet`, `ConfinedMap` + `strictOrder` | ~480 | 2.5–3.5 days |
| Unit tests, `checkAllAllocationFailures` OOM fuzzing, & Rust conformance vector runner | ~600 | 2–3 days |
| **Total (Zig)** | **~1,300 prod + ~600 test** | **9–12 days (~2–2.5 weeks)** |

---

## Cross-Language Verification Strategy (~1.5–2 Days Shared)

1. **Rust Golden Test Vector Generator (`conformance/`)**: Add a small Rust binary/test in this workspace that outputs canonical hex fixtures (and expected `DecodeError` variants for malformed inputs) covering:
   - All primitive boundary values (`0`, `1`, `MAX`, `MIN`, `-1`, `u24`/`u40`/`u48`/`u56`/`u256`/`u1024`, invalid `bool = 0x02`, invalid `u3 = 0x08`, `NonZero = 0`).
   - All 5 length-prefix width transitions (`MAX = 255` vs `256`, `65535` vs `65536`, `16777215` vs `16777216`, `u32::MAX` vs `u32::MAX + 1`).
   - Confinement failures (`len < MIN`, `len > MAX`, truncated stream `Oversize`, trailing byte `DataNotEntirelyConsumed`).
   - `BTreeSet` / `BTreeMap` canonical order edge cases: signed integer keys (`-1` before `0`), multi-byte LE keys (`0x0001` before `0x0100`), duplicate keys, out-of-order keys, and canonically equivalent UTF-8 strings (`"\u{00E9}"` vs `"e\u{0301}"`).
   - Sparse primitive enums, associated-value unions (`order` and `custom` tags), nested `[T; LEN]` arrays, and `RString` charset violations.
2. **Differential Fuzzing via C ABI**: Zig has zero-ceremony C ABI interop; a ~100-line Rust `staticlib` exposing `rust_roundtrip_<type>(ptr, len)` allows `libFuzzer` in CI to assert `rust_decode(bytes) == zig_decode(bytes)` across millions of mutated inputs.
