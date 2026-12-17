# Go Implementation Estimate for `strict-encoding`

## Executive Summary

In the current Rust workspace (`strict_encoding` `3.0.0-beta.1`), roughly **60–65% of the architectural surface** (`StrictType`, `StrictDumb`, `DefineUnion`/`DefineStruct`/`DefineTuple`, `register_*` hooks, `SplitParent`/`Remnant`, and ~2,000 lines of character-enum boilerplate in `rust/src/stl.rs`) exists solely to support downstream `strict_types` schema/AST introspection rather than binary serialization.

Targeting modern **Go (`1.22+`)** for deterministic, byte-for-byte wire compatibility with Rust `strict_encoding` lands **almost tied with Zig in calendar effort (~2–2.5 engineer-weeks)** and **slightly faster than Swift (~2.5–3 weeks)**, with **zero external dependencies** and `CGO_ENABLED=0` in production:

- **Core Go Library (`CGO_ENABLED=0`, Zero Dependencies)**: ~1,400–1,750 LOC production (target ~1,580 LOC) + ~600–800 LOC tests (**8.5–11.5 days / ~2–2.5 engineer-weeks**)
- **Optional `//go:generate` Tool (`cmd/strictgen`)**: +450–650 LOC production + ~250 LOC tests (**+3–4 days**), needed *only* if downstream schemas have dozens of structs/unions where manual field order or variant tags risk drifting from Rust
- **Shared Cross-Language Conformance Suite**: +1.5–2 days

*(Estimates assume 1 senior engineer familiar with binary protocols and Go.)*

---

## Idiomatic Go Architecture for 100% Rust Wire Compatibility

Just as in Zig and Swift, all `strict_types` schema/AST machinery (`StrictType`, `StrictDumb`, `DefineStruct`/`DefineUnion`, `register_*`, `SplitParent`/`Remnant`, and the ~2,000 lines of character enums in `rust/src/stl.rs`) should be omitted.

### 1. Explicit Interfaces (`StrictEncoder`, `StrictDecoder`, `StrictComparer`)
Avoid modeling this after `encoding/json` or `encoding/binary.Read` (`any` + `reflect`). Define value/pointer-explicit interfaces operating over `StrictWriter` and `StrictReader` (which wrap `io.Writer` / `io.Reader` with stream-level `MAX` byte confinement matching `rust/src/reader.rs` and `rust/src/writer.rs`):

```go
type StrictEncoder interface {
    StrictEncode(w *StrictWriter) error
}

type StrictDecoder interface {
    StrictDecode(r *StrictReader) error
}

// Required for deterministic ConfinedSet and ConfinedMap canonical ordering:
type StrictComparer[T any] interface {
    StrictCompare(other T) int // <0, 0, >0 matching Rust's Ord
}
```

### 2. Zero-Sized Phantom `Bounds` Types for Static `MIN_LEN..=MAX_LEN`
Go generics (`[T any]`) do not support integer constants (`const MIN_LEN: usize`), and in Go you almost always decode into a **zero-initialized struct** (`var msg MyMessage; err := strict.Deserialize(raw, &msg)`).

If `minLen` and `maxLen` were stored as struct fields on a `ConfinedSlice`, a zero-initialized destination would have `maxLen == 0` during `StrictDecode` and would not know whether to read a `1`-, `2`-, `3`-, `4`-, or `8`-byte length prefix (`WriteRaw::write_raw_len` in `rust/src/traits.rs`). Encoding bounds as a **zero-sized phantom type parameter** solves this cleanly with `0` bytes of struct overhead:

```go
type Bounds interface {
    MinLen() uint64
    MaxLen() uint64
}

// Example bound (0 bytes in memory; methods devirtualize/inline at compile time):
type Bounds0To255 struct{}
func (Bounds0To255) MinLen() uint64 { return 0 }
func (Bounds0To255) MaxLen() uint64 { return 255 } // -> 1-byte u8 length prefix

type ConfinedSlice[T any, B Bounds] struct {
    items []T
}
```

Provide built-in bound types matching `amplify::confinement` aliases (`Tiny` `0..=255`, `Small` `0..=65535`, `Medium` `0..=16777215`, `Large` `0..=4294967295`, plus `NonEmpty*` `1..=*`), while allowing callers to define custom `MIN..=MAX` bounds in 3 lines. Include a dedicated `ConfinedBytes[B Bounds]` type wrapping `[]byte` so byte buffers read/write in a single `io.ReadFull` / `Write` call rather than looping element-by-element.

### 3. Solving Fixed-Size Arrays `[N]T` Without Const Generics or `reflect`
In Rust (`rust/src/embedded.rs` lines 301–327), `[T; LEN]` (`LEN <= 65535`) encodes `LEN` elements back-to-back with **no length prefix**. Although Go generics cannot abstract over `[N]T` directly, Go fixed arrays have a known length even when zero-initialized, and slicing an array (`arr[:]`) creates a zero-allocation view directly into the array's in-place memory:

```go
// Encodes/decodes any fixed array field (e.g., [32]byte, [16]Uint256) in-place with 0 prefix bytes:
strict.WriteFixedBytes(w, msg.TxID[:]) // fast path for [N]byte
strict.ReadFixedBytes(r, msg.TxID[:])

strict.WriteFixedSlice(w, msg.Keys[:], encodeElem) // generic [N]T via slice view
strict.ReadFixedSlice(r, msg.Keys[:], decodeElem)
```

This completely avoids wrapper types and avoids runtime `reflect.Array` overhead.

### 4. Wide & Non-Power-of-Two Integers (`U1..U7`, `U24..U56`, `U128..U1024`, `I128..I1024`)
Go only provides `uint8`..`uint64` and `int8`..`int64` natively (not even `uint128`/`int128`).
- **Do not use `math/big.Int` as the in-memory representation**: `big.Int` is heap-allocated, sign-magnitude (not two's-complement), and strips leading zero limbs. Provide `ToBigInt()` / `FromBigInt()` helpers only at API boundaries.
- **Represent `U128`, `U256`, `U512`, `U1024` and `I128`, `I256`, `I512`, `I1024` as fixed `[16]byte`, `[32]byte`, `[64]byte`, `[128]byte` little-endian value structs**:
  - In Go, `[N]byte` structs are stack-allocated and natively `comparable` (`==` works out of the box).
  - Wire serialization is a single zero-conversion `w.WriteRaw(v.le[:])` / `r.ReadExact(v.le[:])`.
  - `StrictCompare` for `ConfinedSet`/`ConfinedMap` is ~20 lines of code scanning from MSB (`N-1`) down to `0` (flipping the sign bit `^0x80` on the top byte for `I128..I1024` two's-complement ordering).
- **Sub-byte (`U1..U7`) & odd-byte (`U24`, `U40`, `U48`, `U56`, `I24..I56`)**: Wrap `uint8` / `uint32` / `uint64` with exact `1`/`3`/`5`/`6`/`7`-byte LE encode/decode and range checks.

---

## Critical Go-Specific Determinism & Safety Landmines

### 1. Go's Zero-Value Initialization Breaks Encode-Side Assumptions
In Rust, types like `NonZeroU32`, `U3`, `RString`, `Confined<Vec<T>, 1, 10>`, and `StrictEnum` enforce invariants on construction; `strict_encode` assumes `&self` is already valid.
In Go, **every type has a valid zero value** (`var msg MyStruct` leaves `NonZeroU32` as `0`, `ConfinedSlice` with `MinLen() == 1` at length `0`, `RString` empty, and sparse enums at `0`).
- **Mandatory Go Rule**: `StrictEncode` **must re-validate** all invariants on encode—`NonZero != 0`, `U1..U7` / `U24..U56` upper bounds, valid `StrictEnum` tags, `MinLen() <= len <= MaxLen()`, valid UTF-8 / `RString` charsets, and strict set/map ordering—never assuming a constructor was called.

### 2. Missing Sum Types (`StrictUnion`), `nil` Interfaces, and `Option[T]`
Go has neither `enum` nor tagged unions (`StrictUnion`):
- **Tagged Unions**: If a Rust `enum` with payloads is modeled in Go as a sealed interface (`type Script interface { isScript(); StrictEncoder }`), a zero-initialized struct has `Script == nil`, and Go also permits **typed-nil pointers** inside non-nil interfaces (`var p *P2PKH = nil; var s Script = p` -> `s != nil` is `true`). Prefer a concrete wrapper struct holding an explicit variant `tag uint8` + union state (or guard against both `nil` interface and typed-nil variants on encode, returning `ErrUninitializedUnion`).
- **`Option<T>` (`0x00` = `None`, `0x01` = `Some(T)`)**: **Do not map `Option<T>` to `*T`**. In Go, `*T` cannot unambiguously represent nested `Option<Option<T>>` (`None` vs `Some(None)`), and developers routinely use `*LargeStruct` purely to avoid copies without wanting an extra `0x01` tag byte on the wire. Provide a generic value struct `Option[T]{ some bool; val T }`.

### 3. Go `string` Matches Rust UTF-8 Semantics, with One Subtle Catch
Unlike Swift, Go strings are raw byte slices (`len(s)` is byte count, and `s1 < s2` performs unsigned bytewise comparison, which for valid UTF-8 is **100% identical to Rust's Unicode scalar `Ord` on `String`**).
- **The Catch**: Go `string` is *not* guaranteed to contain valid UTF-8 (`"\xff"` is a legal Go `string` literal). Both `StrictDecode` *and* `StrictEncode` on `ConfinedString[B]` must call stdlib `utf8.ValidString(s)` (returning `ErrInvalidUTF8` on lone surrogates or invalid sequences) to match Rust's `String::from_utf8` in `rust/src/embedded.rs:370`.

### 4. Go `map` Randomization & Canonical `ConfinedSet` / `ConfinedMap`
Go's runtime deliberately randomizes `map[K]V` iteration seed on every `range` loop. Never iterate a Go `map` during encoding. Back `ConfinedSet[T, B]` and `ConfinedMap[K, V, B]` with canonically sorted slices (`[]T` / `[]MapEntry[K, V]`) ordered via `StrictComparer`:
- On **decode**, verify strict monotonicity (`prev.StrictCompare(curr) < 0`) in $O(1)$ per element as items stream in, returning `ErrBrokenSetOrder` / `ErrBrokenMapOrder` (`>`), or `ErrRepeatedSetValue` / `ErrRepeatedMapKey` (`==`), matching `rust/src/embedded.rs:540–605`.
- On **construction / encode**, sort via Go 1.21+ `slices.SortFunc` and reject duplicates.

### 5. Pre-Allocation OOM Panics Are Unrecoverable in Go
In `rust/src/embedded.rs:475`, `Confined<Vec<T>>::strict_decode` reads `len` and calls `Vec::with_capacity(len)` before checking `Confined::try_from`. In Go, an oversized `make([]T, 0, length)` triggers a fatal `runtime: out of memory` crash that **`recover()` cannot catch**, killing the entire process.
- **Mandatory Go Rule**: Immediately after `readRawLen`, check `length < B.MinLen() || length > B.MaxLen()` (`ErrConfinement`) **and** `length > r.Remaining()` (`ErrOversize`, for non-zero-sized `T`), and cap initial slice capacity (`min(length, 4096)`) before growing.

### 6. Reject Architecture-Dependent `int`, `uint`, `uintptr`, and Floats
Go's `int` and `uint` silently change between 32-bit and 64-bit across `GOARCH` targets, breaking cross-platform determinism, and `float32`/`float64` are excluded in `strict_encoding` due to non-canonical `NaN`/`-0.0` bit patterns. Only explicit-width types (`uint8..uint64`, `int8..int64`, and custom `U*`/`I*`/`NonZero*`) should implement `StrictEncoder`/`StrictDecoder`.

---

## Secondary Tooling: Runtime `reflect` vs. `go generate`

1. **Avoid runtime `reflect` on structs**: While Go's `reflect` can iterate struct fields in declaration order, it silently skips or fails to set unexported fields, loses static type checking (allowing someone to accidentally put a raw `int`, `float64`, `*T`, or unconfined `[]byte` in a struct and only discover it at runtime), and adds 5–15x CPU/allocation overhead.
2. **Start with zero codegen**: Hand-writing `StrictEncode` / `StrictDecode` on a Go struct is ~1 line per field (`if err := strict.Encode(w, s.Field); err != nil { return err }`). For `<30` protocol types, stop here.
3. **Add `cmd/strictgen` (`//go:generate`) only if schema size demands it**: If a project maintains dozens of complex Rust-mirrored structs and tagged unions, Go's built-in `go/ast` + `go/types` packages let you write a ~500-line generator that emits static `StrictEncode`, `StrictDecode`, and `StrictCompare` methods (and can reject unexported fields, `int`/`float64`, or missing union tags at `go generate` time) with **zero runtime reflection and zero third-party build dependencies**.

---

## Go Effort & LOC Breakdown

| Component | Est. LOC | Effort |
|---|---|---|
| Core interfaces, `StrictReader` / `StrictWriter`, `WriteCounter`, zero-sized `Bounds`, `MAX_LEN` prefix codec, full-consumption `Deserialize`, typed errors | ~400 | 1.5–2 days |
| Primitives (`Unit`, `Bool`, `uint8..uint64`, `int8..int64`, `U1..U7`, `U24..U56`, `I24..I56`, `[N]byte`-backed `U128..U1024` & `I128..I1024`, `NonZero*` w/ encode+decode checks) | ~500 | 2–2.5 days |
| Fixed-array slice helpers (`arr[:]`), `Option[T]`, `Tuple2..Tuple4`, enum/union helpers, `ConfinedBytes`, `ConfinedSlice` (DoS-safe), sorted `ConfinedSet`/`ConfinedMap`, `ConfinedString`, `ConfinedASCII`, `RString` + 256-bit `stl` charsets | ~680 | 3–4 days |
| `go test` suite, built-in `testing.F` (`go test -fuzz`) targets, & shared Rust golden conformance runner | ~700 | 2–3 days |
| **Subtotal — Go Core (Pure Go, `CGO_ENABLED=0`, Zero Dependencies)** | **~1,580 prod + ~700 test** | **8.5–11.5 days (~2–2.5 weeks)** |
| *(Optional)* `cmd/strictgen` (`//go:generate` AST struct/union/enum generator via stdlib `go/ast` + `go/types`) | +550 prod + 250 test | +3–4 days |

---

## Cross-Language Verification Strategy (~1.5–2 Days Shared)

1. **Rust Golden Test Vector Generator (`conformance/`)**: Add a small Rust binary/test in this workspace outputting canonical hex fixtures and expected `DecodeError` variants across primitive boundaries, all 5 length-prefix width transitions, confinement failures, `BTreeSet`/`BTreeMap` canonical order edge cases, sparse enums, associated-value unions, nested fixed arrays, and `RString` charset violations.
2. **Differential Fuzzing via `testing.F` + Isolated `cgo` Harness**: Keep the library itself 100% pure Go (`CGO_ENABLED=0`), and place a small `cgo` differential test against the Rust `staticlib` in an isolated `conformance/` Go module used only in CI.
