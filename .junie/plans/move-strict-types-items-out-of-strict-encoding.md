---
sessionId: session-261217-213250-vthm
---

# Requirements

### Overview & Goals

**Feasibility & Effort Assessment:**
Moving **100% of everything not used by binary serialization** out of `strict_encoding` and **directly into `strict_types` itself** (Variant 1 — no extra intermediate crate needed) is **cleanly achievable with low-to-medium effort** during the `3.0.0-beta` cycle:

- **Why the orphan rule (`E0117`) blocked moving items previously:** While `StrictType` and `StrictEncode` lived in `strict_encoding`, `strict_types` could neither implement `StrictType`/`StrictEncode` on foreign `amplify` and `confined` types (`u1`–`u7`, `RString`, and the 23 `RestrictedCharSet` enums in `stl.rs`), nor implement `serde::Serialize`/`Deserialize` on `Ident`, `TypeName`, `FieldName`, `VariantName`, `LibName`, `Primitive`, `Sizing`, and `Variant`.
- **How moving `StrictType` to `strict_types` eliminates every orphan-rule blocker:** Once `strict_encoding` is scoped strictly to deterministic confined binary serialization (`StrictEncode`, `StrictDecode`, `StrictSerialize`, `StrictDeserialize`, `StrictWriter`, `StrictReader`) and the `StrictType` trait family (`StrictType`, `StrictDumb`, `StrictProduct`, `StrictTuple`, `StrictStruct`, `StrictSum`, `StrictUnion`, `StrictEnum`, plus schema-builder traits) moves into `strict_types`:
  1. `StrictType` is a **local trait** in `strict_types`, so `strict_types` can legally implement `StrictType`, `StrictSum`, `StrictEnum`, and schema introspection for **every** foreign `amplify`, `confined`, and Rust standard type (`u1`–`u7`, all 23 `RestrictedCharSet`s, `RString`, `Confined<...>`, etc.) with `amplify` and `confined` completely untouched.
  2. `Ident`, `TypeName`, `FieldName`, `VariantName`, `LibName`, `Primitive`, `Sizing`, and `Variant` become **local types** in `strict_types`, so `strict_types` can legally implement both `strict_encoding::{StrictEncode, StrictDecode}` and `serde::{Serialize, Deserialize}` on all of them.
  3. `strict_encoding` sheds **~2,800 lines (~65% of its codebase)**, drops `serde` and `heck` completely, and speeds up enum/union binary encoding and decoding by replacing runtime `VariantName` linear string scans with direct `u8` discriminant matches.

### Scope

#### In Scope
- Removing `ident.rs`, `primitives.rs`, `util.rs`, `stl.rs`, `types.rs`, and `macros.rs` from `strict_encoding`, along with `Byte`, `VariantError`, `LIB_EMBEDDED`, `LIB_NAME_STD`, `STRICT_TYPES_LIB`, and the `serde` Cargo feature.
- Simplifying `StrictEncode`, `StrictDecode`, `StrictWriter`, and `StrictReader` in `strict_encoding` to operate directly over confined `WriteRaw` and `ReadRaw` streams without `TypedWrite`, `TypedRead`, `Define*`, `StructWriter`, or `UnionWriter`.
- Keeping compact binary `StrictEncode`/`StrictDecode` implementations in `embedded.rs` for all Rust primitives, `amplify::num` integers (including 12 lines for `u1`–`u7`), `amplify::Array`, `Confined` collections/strings, and `RString<C1, C, MIN, MAX>` (without requiring `C: StrictEncode` or `StrictDumb`).
- Refactoring `strict_encoding_derive` to derive only `StrictEncode` and `StrictDecode` directly over `WriteRaw`/`ReadRaw`, while continuing to accept `#[strict_type(...)]` so downstream types deriving `#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]` need no duplicate attributes.
- Updating `strict_encoding_test`, `no_std` integration tests, and documentation in this repository.
- Porting all extracted traits, macros, AST metadata types, `Std` STL schemas, `serde` implementations, and `#[derive(StrictDumb, StrictType)]` directly into the sibling repository at `../strict-types` (`/home/prime/Repositories/strict-types`), upgrading it to `3.0.0-beta.1` (`amplify 5.0.0-beta.4`, `path = "../strict-encoding/rust"`, and `confined = { path = "../confined" }`) and verifying golden `Std` and `StrictTypes` STL commitments.

#### Out of Scope
- Modifying `amplify` or `confined` upstream crates.
- Creating an additional standalone crate between `strict_encoding` and `strict_types` (since `strict_types` is the sole consumer of all extracted items).
- Changing any binary wire format produced or accepted by `StrictEncode` / `StrictDecode`.

### User Stories
- As a **crate author needing only deterministic confined binary serialization**, I want `strict_encoding` to compile with minimal code, zero type-system AST bloat, and no `serde`/`heck` dependencies so my `no_std` builds stay small and fast.
- As a **maintainer of `strict_types`**, I want all `StrictTypes` AST types (`Ident`..`LibName`, `Primitive`, `Sizing`, `Variant`, `TypeInfo`), `Std` STL definitions (`Bool`, `U1`–`U7`, character sets), `StrictType`, and `serde` implementations to live directly inside `strict_types` without orphan-rule workarounds.
- As a **downstream RGB / BP / AluVM developer**, I want `#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]` with a single `#[strict_type(...)]` attribute on structs and enums to continue working ergonomically without duplicating attributes.

### Functional Requirements
1. **Binary Wire Compatibility:** Every primitive, `NonZeroU*`, `bool`, `u1`–`u1024`, `i8`–`i1024`, tuple, array `[T; LEN]`, `Option<T>`, `Box<T>`, `Confined` collection/string, `RString`, derived struct, derived primitive enum, and derived associated union must encode and decode to the exact same byte sequence as before.
2. **Attribute Coexistence & Bare `crate` Default:** `strict_encoding_derive` (`StrictEncode`, `StrictDecode`) must accept `#[strict_type(...)]` (and optionally `#[strict_encoding(...)]`), treating `lib`, `rename`, `dumb`, `into_u8`, and `try_from_u8` as optional ignored parameters while enforcing `tags = repr | order | custom`, `tag = ...`, `skip`, non-empty field counts (`1..=255`), and unique `u8` variant tags. Both `strict_encoding_derive` and `strict_types_derive` must default the `crate` argument's value to `crate` when given as a bare flag (`#[strict_type(..., crate)]` / `#[strict_encoding(..., crate)]`), while defaulting to `strict_encoding` / `strict_types` when `crate` is omitted and still accepting explicit `crate = path` overrides; no `crate = crate` annotations shall remain in `../strict-types`.
3. **`StrictDumb`-Free Array & Collection Decoding:** `[T; LEN]` and `Array<T, LEN, REVERSE_STR>` in `strict_encoding` must decode safely without `T: StrictDumb` (preserving stack-allocated bulk reads for `[u8; LEN]`).
4. **Complete `strict_types` Ownership:** `strict_types` must own `StrictType`, `StrictDumb`, `#[derive(StrictType, StrictDumb)]`, `Ident`..`LibName`, `Primitive`, `Sizing`, `Variant`, `TypeInfo`, `TypeClass`, `VariantError`, `Byte`, `Std` STL types, and all `serde` implementations, producing identical `SemId` commitments for `StrictTypes` and `Std` STLs.

### Non-Functional Requirements
- Preserve `#![no_std]` (with `alloc`) and `#![forbid(unsafe_code)]` across `strict_encoding`.
- Enforce static `MAX` size confinement and OOM-safe preallocation bounds (`64 KiB` cap in `strict_decode_vec`) on untrusted length prefixes.
- Eliminate runtime O(N) variant-name lookups during binary union encoding and decoding.

# Technical Design

### Current Implementation

An audit of `rust/src/` (3,006 LOC) and `rust/derive/src/` (1,190 LOC) shows that `strict_encoding` currently mixes two distinct responsibilities:
1. **Confined binary serialization** (`WriteRaw`, `ReadRaw`, `StrictWriter`, `StrictReader`, `StrictSerialize`, `StrictDeserialize`, and binary impls in `embedded.rs`).
2. **Strict Type System metadata & schema introspection** kept here historically for `strict_types` and coherence:
   - **Zero internal binary callers:** `Variant` + 70-line custom `_serde` (`rust/src/util.rs`), `TypeInfo`/`TypeClass`/`strict_type_info()` (`rust/src/types.rs`), `LibName`/`libname!` & `Ident`/`ident!` (`rust/src/ident.rs`, `rust/src/macros.rs`), `DefineEnum`/`WriteEnum` (`rust/src/traits.rs`, `rust/src/writer.rs`), `NumInfo`/`NumSize`/`NumCls` (`rust/src/primitives.rs`), `Byte` (`rust/src/embedded.rs`), and the entire `serde` feature (`rust/Cargo.toml`).
   - **Coupled only via `TypedWrite` / `TypedRead` introspection wrappers:** `Primitive` (`primitives.rs`), `Sizing` (`util.rs`), `TypeName`/`FieldName`/`VariantName` (`ident.rs`), `StrictType`/`StrictProduct`/`StrictTuple`/`StrictStruct`/`StrictSum`/`StrictUnion`/`StrictEnum`/`StrictDumb` (`types.rs`), `StructWriter`/`UnionWriter` (`writer.rs`), `TupleReader`/`StructReader` (`reader.rs`), and `derive_type.rs`/`derive_dumb.rs` (`rust/derive/src/`).
   - **Foreign-type `Std` STL impls (`rust/src/stl.rs`):** `Bool`, `U1`–`U7`, `amplify::num::{u1..u7}`, and all 23 `amplify::confined::RestrictedCharSet` enums (`AsciiSym`, `AsciiPrintable`, `AlphaCaps`, ..., `AlphaNumLodash` — all 23 now residing in `../confined` in the current `amplify5` working tree). Under Rust's coherence rule (`E0117`), `impl StrictType for AlphaCaps` could not move to `strict_types` as long as `StrictType` was defined in `strict_encoding`.

Inspection of the sibling `../strict-types` repository (`/home/prime/Repositories/strict-types`, currently on `master` at `2.9.1` without a `derive/` subcrate yet) confirms:
- `../strict-types/src/typelib/transpile.rs` (`LibBuilder`, `StructBuilder`, `UnionBuilder`) is the **sole consumer** of `TypedWrite`, `StructWriter`, `UnionWriter`, `DefineEnum`/`WriteEnum`, `DefineStruct`/`WriteStruct`, `DefineTuple`/`WriteTuple`, `DefineUnion`/`WriteUnion`, and `SplitParent`/`StrictParent`/`TypedParent`.
- `../strict-types/src/stl.rs` already asserts the exact golden commitments `LIB_ID_STD` (`stl:gonrTQ8L-...#delete-roman-hair`) and `LIB_ID_STRICT_TYPES` (`stl:6Z6S5ztA-...#henry-heart-survive`).
- `../strict-types/src/value/decode.rs` and `../strict-types/src/value/encode.rs` already operate directly over `ReadRaw` and `WriteRaw`.

### Key Decisions

1. **Move Everything Unused Directly into `strict_types` (Variant 1 — Zero New Crates):**
   Since `strict_types` is the sole consumer of `StrictType`, AST metadata, `serde` schemas, and `Std` STL definitions, moving them directly into `strict_types` avoids publishing or maintaining an intermediate crate.
2. **Move the `StrictType` & `StrictDumb` Trait Family to `strict_types` to Solve `E0117`:**
   Making `StrictType`, `StrictProduct`, `StrictTuple`, `StrictStruct`, `StrictSum`, `StrictUnion`, `StrictEnum`, and `StrictDumb` local traits of `strict_types` makes implementing them for foreign `amplify` and `confined` types (`u1`–`u7`, all 23 `RestrictedCharSet` enums, `RString`, `Confined<...>`) 100% legal in `strict_types` with zero upstream changes to `amplify` or `confined`.
3. **Pure `WriteRaw` / `ReadRaw` Binary Traits & Direct `u8` Jump-Table Codecs in `strict_encoding`:**
   `StrictEncode` and `StrictDecode` drop their `: StrictType` supertrait bound and operate directly on `W: WriteRaw` and `&mut impl ReadRaw` (`StrictWriter<W>` implements `WriteRaw`; `StrictReader<R>` implements `ReadRaw`). Derived union/enum codecs match `u8` variant tags directly instead of building `DefineUnion` closures or scanning `ALL_VARIANTS` by `VariantName` at runtime.
4. **Shared `#[strict_type(...)]` Attribute Compatibility & Bare `crate` Default Across Both Derive Crates:**
   In Rust, `strict_types_derive::StrictType` and `strict_encoding_derive::{StrictEncode, StrictDecode}` can both declare `attributes(strict_type)`. Making `lib`, `rename`, `dumb`, `into_u8`, and `try_from_u8` optional no-ops in `strict_encoding_derive` lets downstream crates keep writing a single `#[strict_type(lib = ..., tags = ...)]` attribute when deriving all four traits, while binary-only crates omit `lib = ...`. Declaring `ATTR_CRATE` with `ArgValueReq::Required { class: ValueClass::Path, default: Some(Value::from(parse_quote!(crate) as syn::Type)) }` in both `rust/derive/src/params.rs` and `../strict-types/derive/src/params.rs` makes bare `#[strict_type(..., crate)]` (and `#[strict_encoding(..., crate)]`) default its value to `crate` instead of requiring `crate = crate`, while omitting `crate` altogether continues to default to `strict_encoding` / `strict_types` for external callers.
5. **Safe `StrictDumb`-Free `[T; LEN]` Decoding & Thin `u1`–`u7` / `bool` Retention:**
   `[T; LEN]::strict_decode_array` uses `T::strict_decode_vec::<LEN>(reader, LEN)` converted via `<[T; LEN]>::try_from`, while `u8` retains its stack `[0u8; LEN]` `read_raw_array` fast path — keeping `#![forbid(unsafe_code)]` without needing `StrictDumb` (and unlocking non-`Copy` arrays). `embedded.rs` retains 10-line binary impls for `bool` and `amplify::num::{u1..u7}` (without `Bool` or `U1`–`U7` wrapper enums) and encodes `RString<C1, C, MIN, MAX>` directly from bytes without `C: StrictEncode`, while `rust/src/lib.rs` re-exports `amplify::confined::{rstr, CharsetError, InvalidRString, RString, RestrictedCharSet}`.
6. **Direct Workspace & `3.0.0-beta.1` Integration in `../strict-types`:**
   - Convert `../strict-types` into a workspace containing `strict_types` and `../strict-types/derive` (`strict_types_derive`) at `3.0.0-beta.1`, depending on `strict_encoding = { version = "3.0.0-beta.1", path = "../strict-encoding/rust" }`, `amplify = "5.0.0-beta.4"`, and `[patch.crates-io] confined = { path = "../confined" }`.
   - Preserve uncommitted `amplify5`-branch changes in `strict-encoding`'s working tree (`ident.rs`, `stl.rs`, `types.rs`) by staging them directly into `../strict-types` before deleting them from `strict-encoding`.
   - Port `TypedWrite`, `Define*`, `Write*`, `StructWriter`, and `UnionWriter` behind `StrictType::strict_build<W: TypedWrite>(&self, writer: W) -> Result<W, IoError>` so `../strict-types/src/typelib/transpile.rs` (`LibBuilder`) simply switches `T: StrictEncode` / `.strict_encode(...)` to `T: StrictType` / `.strict_build(...)`, guaranteeing bit-for-bit preservation of `LIB_ID_STD` and `LIB_ID_STRICT_TYPES`.
   - Avoid `strict_encoding 2.x` version conflicts in `../strict-types` optional features by configuring `ascii-armor` with `default-features = false, features = ["base85"]` (using a local `StrictArmor` bridge on `TypeLib`, `SymbolicSys`, and `TypeSystem`) and adapting/inlining the 110-line `vesper` `TExpr` boundary in `../strict-types/src/layout/{vesper,translate}.rs`.

### Proposed Changes

Inside `strict_encoding`, `traits.rs`, `writer.rs`, and `reader.rs` shed all structural schema state machines (`StructWriter`, `UnionWriter`, `TupleReader`, `StructReader`, `Define*`, `Write*`, `Read*`). `StrictWriter<W>` and `StrictReader<R>` remain ergonomic constructors (`in_memory`, `counter`, `sink`, `stream`, `stdout`, `stderr`, `unbox`, `into_cursor`) that implement `WriteRaw` and `ReadRaw` directly.

Inside `strict_encoding_derive`, `derive_encode.rs` and `derive_decode.rs` emit flat field-by-field calls for structs/tuples and direct `u8` tag matches for primitive and associated enums, plus a compile-time `const` block checking variant-tag uniqueness (replacing the old runtime `StrictSum::strict_check_variants()` panic).

Inside `strict_types`, `StrictType` gains a schema-registration method (`fn strict_build<W: TypedWrite>` or static `fn strict_define<D: TypeDefiner>`) generated by `strict_types_derive::StrictType` using the ported `TypedWrite`/`Define*` traits, decoupling `LibBuilder` from `StrictEncode` while preserving identical AST construction and `SemId`s.

### Data Models / Contracts

```rust
// === strict_encoding (rust/src/traits.rs) ===
pub trait StrictEncode {
    fn strict_encode<W: WriteRaw>(&self, writer: W) -> Result<W, IoError>;

    #[inline]
    fn strict_write(&self, writer: impl WriteRaw) -> Result<(), IoError> {
        self.strict_encode(StrictWriter::with(writer)).map(|_| ())
    }

    #[doc(hidden)]
    #[inline]
    fn strict_encode_slice<W: WriteRaw, const MAX_LEN: usize>(
        slice: &[Self],
        mut writer: W,
    ) -> Result<W, IoError>
    where
        Self: Sized,
    {
        for item in slice {
            writer = item.strict_encode(writer)?;
        }
        Ok(writer)
    }
}

pub trait StrictDecode: Sized {
    fn strict_decode(reader: &mut impl ReadRaw) -> Result<Self, DecodeError>;

    #[inline]
    fn strict_read(reader: impl ReadRaw) -> Result<Self, DecodeError> {
        let mut r = StrictReader::with(reader);
        Self::strict_decode(&mut r)
    }

    #[doc(hidden)]
    #[inline]
    fn strict_decode_array<const LEN: usize>(
        reader: &mut impl ReadRaw,
    ) -> Result<[Self; LEN], DecodeError> {
        let vec = Self::strict_decode_vec::<LEN>(reader, LEN)?;
        <[Self; LEN]>::try_from(vec).unwrap_or_else(|_| unreachable!())
    }

    #[doc(hidden)]
    fn strict_decode_vec<const MAX_LEN: usize>(
        reader: &mut impl ReadRaw,
        len: usize,
    ) -> Result<Vec<Self>, DecodeError>;
}
```

```rust
// === Generated by strict_encoding_derive for Associated Enums / Unions ===
#[automatically_derived]
impl StrictEncode for Payload {
    fn strict_encode<W: strict_encoding::WriteRaw>(
        &self,
        mut writer: W,
    ) -> Result<W, strict_encoding::IoError> {
        const _: () = { /* compile-time duplicate u8 tag assertion */ };
        match self {
            Self::Empty => (0x10 as u8).strict_encode(writer),
            Self::Tuple(_0, _, _2) => {
                writer = (0x20 as u8).strict_encode(writer)?;
                writer = _0.strict_encode(writer)?;
                _2.strict_encode(writer)
            }
        }
    }
}

#[automatically_derived]
impl StrictDecode for Payload {
    fn strict_decode(
        reader: &mut impl strict_encoding::ReadRaw,
    ) -> Result<Self, strict_encoding::DecodeError> {
        let tag = u8::strict_decode(reader)?;
        match tag {
            x if x == 0x10 as u8 => Ok(Self::Empty),
            x if x == 0x20 as u8 => Ok(Self::Tuple(
                strict_encoding::StrictDecode::strict_decode(reader)?,
                Default::default(),
                strict_encoding::StrictDecode::strict_decode(reader)?,
            )),
            wrong => Err(strict_encoding::DecodeError::UnionTagNotKnown(
                core::any::type_name::<Self>().into(),
                wrong,
            )),
        }
    }
}
```

```rust
// === Ported to strict_types ===
pub trait StrictType: Sized {
    const STRICT_LIB_NAME: &'static str;
    const IS_U8: bool = false;

    fn strict_name() -> Option<TypeName> { ... }
    fn strict_build<W: TypedWrite>(&self, writer: W) -> Result<W, IoError>; // or static TypeDefiner
}
```

### File Structure

```text
strict-encoding/
├── Cargo.toml                        # Modified: drop workspace `serde` dependency
├── README.md                         # Modified: document pure binary encoding scope
└── rust/
    ├── Cargo.toml                    # Modified: drop `serde`, `ciborium`, `serde_json`, `serde_yaml`
    ├── README.md                     # Modified: update traits & feature flags (`derive`, `std`, `all`)
    ├── src/
    │   ├── lib.rs                    # Modified: export only binary traits, errors, reader/writer
    │   ├── error.rs                  # Modified: remove `VariantError` (moved to `strict_types`)
    │   ├── traits.rs                 # Modified: keep `WriteRaw`, `ReadRaw`, `StrictEncode/Decode`, `StrictSerialize/Deserialize`
    │   ├── writer.rs                 # Modified: keep `StrictWriter<W>` + `impl WriteRaw` (~95 LOC)
    │   ├── reader.rs                 # Modified: keep `StrictReader<R>` + `impl ReadRaw` (~85 LOC)
    │   ├── embedded.rs               # Modified: pure binary impls (`bool`, `u1..u1024`, `RString`, `Confined`, `[T; LEN]`); remove `Byte`
    │   ├── test.rs                   # Modified: binary roundtrip & confinement unit tests
    │   ├── ident.rs                  # Moved to `strict_types`
    │   ├── primitives.rs             # Moved to `strict_types`
    │   ├── util.rs                   # Moved to `strict_types`
    │   ├── stl.rs                    # Moved to `strict_types`
    │   ├── types.rs                  # Moved to `strict_types`
    │   └── macros.rs                 # Moved to `strict_types`
    ├── tests/
    │   └── no_std.rs                 # Modified: test `no_std` binary roundtrips without `StrictType`/`Ident`
    ├── derive/
    │   ├── Cargo.toml                # Modified: drop `heck`
    │   ├── README.md                 # Modified: document `StrictEncode` / `StrictDecode` attributes
    │   ├── src/
    │   │   ├── lib.rs                # Modified: export `StrictEncode` and `StrictDecode` only
    │   │   ├── params.rs             # Modified: make `lib`/`rename`/`dumb`/`into_u8`/`try_from_u8` optional; bare `crate` defaults to `crate`
    │   │   ├── derive_encode.rs      # Modified: direct `WriteRaw` & `u8` tag codegen + const tag uniqueness check
    │   │   ├── derive_decode.rs      # Modified: direct `ReadRaw` & `u8` tag match codegen
    │   │   ├── derive_type.rs        # Moved to `strict_types_derive`
    │   │   └── derive_dumb.rs        # Moved to `strict_types_derive`
    │   └── tests/
    │       ├── base.rs               # Modified: binary derive tests
    │       ├── type.rs               # Moved to `strict_types_derive`
    │       └── dumb.rs               # Moved to `strict_types_derive`
    └── test_helpers/
        └── src/lib.rs                # Modified: update doctests to derive only `StrictEncode, StrictDecode`

../strict-types/
├── Cargo.toml                        # Modified: 3.0.0-beta.1 workspace (`strict_types` + `derive`), `amplify 5.0.0-beta.4`, path to `../strict-encoding/rust` & `../confined`
├── derive/                           # Added (`strict_types_derive`): `#[derive(StrictDumb, StrictType)]`
│   ├── Cargo.toml
│   ├── src/
│   │   ├── lib.rs                    # Ported from `strict-encoding/rust/derive`: `StrictDumb`, `StrictType`
│   │   ├── params.rs                 # Ported attribute parser (`strict_types` when omitted, `crate` default on bare `crate`)
│   │   ├── derive_dumb.rs            # Ported from `strict-encoding/rust/derive/src/derive_dumb.rs`
│   │   └── derive_type.rs            # Ported metadata + `StrictType::strict_build<W: TypedWrite>` codegen
│   └── tests/
│       ├── dumb.rs                   # Ported from `strict-encoding/rust/derive/tests/dumb.rs`
│       └── type.rs                   # Ported from `strict-encoding/rust/derive/tests/type.rs`
├── src/
│   ├── lib.rs                        # Modified: export local `StrictType`, `StrictDumb`, `Ident`..`LibName`, `Primitive`, `Sizing`, `Variant`, `derive`, `stl`, and re-export `strict_encoding`
│   ├── macros.rs                     # Modified: merge `ident!`/`tn!`/`fname!`/`vname!`/`libname!`/`strict_dumb!`/`impl_strict_*` macros
│   ├── ident.rs                      # Moved from `strict-encoding/rust/src/ident.rs` (working-tree `Cow<'static, str>` version)
│   ├── primitives.rs                 # Moved from `strict-encoding/rust/src/primitives.rs`
│   ├── types.rs                      # Moved from `strict-encoding/rust/src/types.rs` + `VariantError` + `StrictType::strict_build`
│   ├── builder.rs                    # Moved `TypedWrite`, `Define*`, `Write*`, `StructWriter`, `UnionWriter` + embedded `StrictType` impls (`Byte`, primitives, `Confined`, `RString`)
│   ├── util.rs                       # Modified: merge `Sizing` and `Variant` (with custom `_serde`)
│   ├── stl.rs                        # Modified: merge `Bool`, `U1`–`U7`, `u1`–`u7`, and 23 `RestrictedCharSet` `StrictType` impls with `std_stl()` / `strict_types_stl()`
│   ├── ast/encoding.rs               # Modified: `UnionVariants` `StrictEncode`/`StrictDecode` over `WriteRaw`/`ReadRaw` + `StrictType`
│   ├── layout/{vesper,translate}.rs  # Modified: `amplify 5` + local `Ident` adapter for `vesper`
│   ├── typelib/{transpile,serialize,*} # Modified: `LibBuilder` uses `StrictType::strict_build`; `amplify::confined` & `amplify::io`; local `StrictArmor`
│   ├── typesys/*                     # Modified: `amplify::confined` & local `StrictArmor`
│   └── value/{decode,encode,*}       # Modified: `amplify::confined` & `amplify::io`; `WriteRaw`/`ReadRaw`
└── tests/
    ├── byte_str.rs                   # Modified: import from `strict_types`
    ├── dependencies.rs               # Modified: import `stl::{AlphaLodash, Bool}` and traits from `strict_types`
    └── reflect.rs                    # Modified: verify `TypeLib`, `SymbolicSys`, `AsciiArmor`, and `Vesper` layout
```

### Architecture Diagram

```mermaid
graph LR
  AMP[amplify and confined] --> SE[strict_encoding WriteRaw ReadRaw StrictEncode StrictDecode]
  SED[strict_encoding_derive StrictEncode StrictDecode] --> SE
  AMP --> ST[strict_types StrictType StrictDumb Ident Primitive Sizing Variant Std STL serde]
  SE --> ST
  STD[strict_types_derive StrictType StrictDumb] --> ST
```

### Risks

- **Silent Duplicate Variant Tags Without `StrictType`:** Previously `StrictSum::strict_check_variants()` caught duplicate custom/repr `u8` tags at test/schema time. *Mitigation:* Emit a zero-cost `const _: () = { ... };` O(N^2) check over the `<= 256` variant `u8` tags inside `#[derive(StrictEncode)]` so duplicate tags fail at **compile time**.
- **`into_u8` / `try_from_u8` Duplicate Impl Collisions:** If both `StrictEncode` and `StrictType` emitted `From<Enum> for u8` / `TryFrom<u8> for Enum`, deriving both would collide. *Mitigation:* Keep `into_u8` / `try_from_u8` generation exclusively in `strict_types_derive::StrictType`, while `strict_encoding_derive` matches variant discriminants directly without requiring `From`/`TryFrom` impls.
- **`#[repr(u8)]` Non-Literal Discriminant Expressions in `match`:** Expressions like `Self::Alpha as u8` cannot appear directly as literal patterns in Rust `match` arms. *Mitigation:* Emit `x if x == (Self::Alpha as u8) => ...` (matching current `derive_type.rs:117`) or scoped `const` items per variant.

# Testing

### Validation Approach

Validation will verify both compile-time decoupling (zero remaining references to `StrictType`, `Ident`, `Primitive`, `Sizing`, `Variant`, `serde`, or `heck` in `strict-encoding`) and 100% binary wire compatibility across `no_std` and `std` configurations using Cargo test suites.

### Key Scenarios
- **Workspace Test Matrix in `strict-encoding`:**
  - `cargo test --workspace --all-targets`
  - `cargo test -p strict_encoding --no-default-features` (`no_std` core without `derive` or `std`)
  - `cargo test -p strict_encoding --no-default-features --features derive` (`no_std` + proc macros)
  - `cargo test -p strict_encoding --all-features`
- **Workspace Test Matrix in `../strict-types`:**
  - `cargo test --manifest-path ../strict-types/Cargo.toml --no-default-features`
  - `cargo test --manifest-path ../strict-types/Cargo.toml --all-features --all-targets`
  - Verify `stl::test::std_lib_id` (`LIB_ID_STD`) and `stl::test::strict_types_lib_id` (`LIB_ID_STRICT_TYPES`) match the exact golden commitment strings without change.
- **Wire-Format Parity Checks:**
  - Primitives (`bool`, `u1`–`u7`, `u8`–`u1024`, `i8`–`i1024`, `NonZeroU8`–`NonZeroU128`, `()`) match existing little-endian and tag byte vectors in `rust/src/test.rs`.
  - Composite and confined types (`Option<T>`, `Box<T>`, tuples `1..=12`, `[T; LEN]`, `Bytes32`, `Confined<Vec<T>>`, `Confined<VecDeque<T>>`, `Confined<BTreeSet<T>>`, `Confined<BTreeMap<K, V>>`, `Confined<String>`, `Confined<AsciiString>`, and `RString<AlphaNumLodash, AlphaNumLodash, 1, 16>`) pass exact byte-vector roundtrips via `strict_encoding_test`.
- **Attribute Coexistence Checks in `strict_encoding_derive` & `strict_types_derive`:**
  - Structs and enums annotated with full `#[strict_type(lib = "TestLib", rename = "...", dumb = ..., tags = custom, into_u8, try_from_u8)]` compile cleanly when deriving only `#[derive(StrictEncode, StrictDecode)]` AND when deriving `#[derive(StrictEncode, StrictDecode)]` without `lib = ...`.
  - Bare `#[strict_type(..., crate)]` and `#[strict_encoding(..., crate)]` resolve `strict_crate` to `crate`, omitted `crate` resolves to `strict_encoding` / `strict_types`, explicit `crate = custom::path` resolves to `custom::path`, non-path `crate = 123` fails with `"expected a path"`, and zero `crate = crate` occurrences remain in `../strict-types`.

### Edge Cases
- **Invalid Enum / Bool / NonZero Payloads:** Decoding `2u8` as `bool` returns `DecodeError::InvalidBool(2)`; decoding out-of-range byte `2u8` as `u1` or an unknown primitive enum tag returns `DecodeError::EnumTagNotKnown`; unknown associated enum tag returns `DecodeError::UnionTagNotKnown`; zero natural returns `DecodeError::ZeroNatural`.
- **Compile-Time Rejections in `strict_encoding_derive`:** Unit structs, unions, uninhabited enums, structs/variants with all fields marked `#[strict_type(skip)]`, enums with `> 256` variants, primitive enums with `tags != repr`, `tags = custom` variants missing `tag = ...`, and duplicate `u8` variant tags all fail proc-macro expansion or `const` evaluation.
- **Confinement & Truncated Stream OOM Protection:** Truncated `[0xFF; 4]` length prefixes on `Confined<Vec<u64>, 0, { u32::MAX as usize }>` and large `[T; LEN]` arrays fail with `DecodeError::Io(UnexpectedEof)` without panicking on allocation; trailing bytes trigger `DeserializeError::DataNotEntirelyConsumed`.

### Test Changes
- Update `rust/src/test.rs` to remove `NonZeroU*::strict_name()` and manual `StrictType`/`StrictTuple` impls on `Blob`, adding `bool` and `u1`–`u7` roundtrip and invalid-tag rejection tests.
- Update `rust/tests/no_std.rs` to test `NoStdPacket` binary serialization/deserialization without `Ident`, `VariantError`, `StrictDumb`, or `StrictType`.
- Update `rust/derive/src/lib.rs` and `rust/derive/tests/base.rs` for binary-only derive assertions (including duplicate variant tag rejection), moving `rust/derive/tests/type.rs` and `rust/derive/tests/dumb.rs` with `derive_type.rs`/`derive_dumb.rs` into `strict_types`.

# Delivery Steps

### ✓ Step 1: Stage extracted modules into ../strict-types and strip strict_encoding core
`strict_encoding` compiles as a pure `no_std` + `alloc` binary serialization core over `WriteRaw` and `ReadRaw` with zero `StrictType`, `StrictDumb`, or `serde` dependencies, and all working-tree schema modules are preserved in `../strict-types`.

- Copy the current working-tree versions of `rust/src/{ident,primitives,util,stl,types,macros}.rs`, `rust/derive/src/{derive_type,derive_dumb}.rs`, and `rust/derive/tests/{type,dumb}.rs` into `../strict-types` staging paths first so uncommitted `amplify5` / `confined` adaptations (`Cow<'static, str>` identifiers, `CharsetError`, 23 `confined` charsets, `StrictEnum: TryFrom<u8>`) are preserved before deletion from `strict-encoding`.
- Update `Cargo.toml` and `rust/Cargo.toml` in `strict-encoding` to remove optional `serde` (`serde`, `ciborium`, `serde_json`, `serde_yaml`) and drop the `serde` feature flag.
- Remove `rust/src/{ident,primitives,util,stl,types,macros}.rs` and the `LIB_EMBEDDED`, `LIB_NAME_STD`, and `STRICT_TYPES_LIB` constants from `rust/src/lib.rs`, while re-exporting `amplify::confined::{rstr, CharsetError, InvalidRString, RString, RestrictedCharSet}`.
- Simplify `rust/src/traits.rs`, `rust/src/writer.rs`, and `rust/src/reader.rs` by removing `TypedWrite`, `TypedRead`, `Define*`, `WriteTuple`/`WriteStruct`/`WriteEnum`/`WriteUnion`, `ReadTuple`/`ReadStruct`/`ReadUnion`, `StructWriter`, `UnionWriter`, `TupleReader`, and `StructReader`, implementing `WriteRaw` directly on `StrictWriter<W>` and `ReadRaw` directly on `StrictReader<R>`.
- Remove `VariantError` from `rust/src/error.rs` (moving it with `StrictEnum` to `../strict-types`).
- Update `rust/src/embedded.rs` to drop `Byte`, `IS_U8`, `StrictType`/`StrictSum`/`StrictProduct` impls, and `register_*` calls; add compact binary `StrictEncode`/`StrictDecode` impls for `bool` and `amplify::num::{u1..u7}`; decouple `RString<C1, C, MIN, MAX>` from `C: StrictEncode`; and implement `[T; LEN]::strict_decode_array` safely via `strict_decode_vec` (keeping the stack `read_raw_array` override on `u8`).
- Update unit tests in `rust/src/test.rs` (replacing manual `StrictType`/`StrictTuple` boilerplate on `Blob` and `NonZeroU*::strict_name()` assertions with pure binary roundtrip and confinement tests) and verify `cargo test -p strict_encoding --lib --no-default-features`.

### ✓ Step 2: Refactor strict_encoding_derive to pure binary codegen
`strict_encoding_derive` generates direct positional field and `u8`-tag jump-table codecs from `#[strict_type(...)]` without `StrictType`, `StrictDumb`, or `heck`.

- Remove `rust/derive/src/derive_type.rs`, `rust/derive/src/derive_dumb.rs`, their entry points in `rust/derive/src/lib.rs`, and the `heck` dependency in `rust/derive/Cargo.toml`.
- Update `rust/derive/src/params.rs` to accept `#[strict_type(...)]` (and optionally `#[strict_encoding(...)]`) with `lib`, `rename`, `dumb`, `into_u8`, and `try_from_u8` parsed as optional ignored parameters so downstream types deriving `#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]` share a single attribute cleanly.
- Rewrite `rust/derive/src/derive_encode.rs` and `rust/derive/src/derive_decode.rs` to emit direct sequential field reads/writes over `WriteRaw`/`ReadRaw` for structs and tuple structs, direct `u8` tag matches for primitive and associated enums (resolving `tags = repr | order | custom` and `#[strict_type(tag = ...)]` directly), and a compile-time `const` assertion rejecting duplicate `u8` variant tags.
- Remove `rust/derive/tests/type.rs` and `rust/derive/tests/dumb.rs`, update `rust/derive/tests/base.rs` and unit tests in `rust/derive/src/lib.rs` to test structs, tuple structs, skipped fields, primitive enums, associated unions, and compile-time error cases, and verify `cargo test -p strict_encoding_derive`.

### ✓ Step 3: Update strict-encoding test helpers, no_std suite, and documentation
All workspace crates in `strict-encoding` (`strict_encoding`, `strict_encoding_derive`, `strict_encoding_test`) pass `no_std`, `std`, and roundtrip test suites with updated v3.0 documentation.

- Update doc-tests and imports in `rust/test_helpers/src/lib.rs` so roundtrip examples derive only `#[derive(Clone, PartialEq, Eq, Debug, StrictEncode, StrictDecode)]` without requiring `StrictType`, `StrictDumb`, or `lib = "..."`.
- Update `rust/tests/no_std.rs` to test `NoStdPacket`, `Mode`, `Payload`, `RString<AlphaNumLodash, AlphaNumLodash, 1, 16>`, `Confined` collections, `StrictWriter::sink`/`counter`, and `StrictReader` confinement limits without `Ident`, `VariantError`, `StrictDumb`, or `StrictType`.
- Update `README.md`, `rust/README.md`, and `rust/derive/README.md` to document the v3.0 architectural boundary (`strict_encoding` for confined deterministic binary serialization vs. `strict_types` for `StrictType`, `StrictDumb`, and schema/STL introspection) and updated feature flags (`derive`, `std`, `all`).
- Run `cargo test --workspace --all-targets`, `cargo test -p strict_encoding --no-default-features`, `cargo test -p strict_encoding --no-default-features --features derive`, and `cargo test --all-features` to confirm clean builds and zero warnings.

### ✓ Step 4: Create strict_types_derive and port StrictType, AST metadata, and Std STL into ../strict-types
`../strict-types` has a `derive/` proc-macro crate (`strict_types_derive`) and owns `StrictType`, `StrictDumb`, AST metadata types, `TypedWrite` builder helpers, `Std` STL definitions, and `serde` serialization.

- Update `../strict-types/Cargo.toml` to a `3.0.0-beta.1` workspace (`members = [".", "derive"]`), linking `strict_encoding = { version = "3.0.0-beta.1", path = "../strict-encoding/rust" }`, `amplify = "5.0.0-beta.4"`, and `[patch.crates-io] confined = { path = "../confined" }`, and dropping `"strict_encoding/serde"` from the `serde` feature.
- Create `../strict-types/derive` (`strict_types_derive` with `heck`, `syn`, `quote`, `proc-macro2`, `amplify_syn`), porting `derive_dumb.rs` and `derive_type.rs` plus `TypedWrite`-based `StrictType::strict_build` generation (defaulting `#[strict_type(crate = ...)]` to `strict_types` and using `crate = crate` inside `strict_types` itself).
- Integrate `ident.rs` (`Ident`, `TypeName`, `FieldName`, `VariantName`, `LibName`), `primitives.rs` (`Primitive`, `NumInfo`, `NumSize`, `NumCls`), `util.rs` (`Sizing`, `Variant` + custom `_serde`), `macros.rs`, `types.rs` (`StrictDumb`, `StrictType`, `StrictProduct`, `StrictTuple`, `StrictStruct`, `StrictSum`, `StrictUnion`, `StrictEnum`, `TypeClass`, `TypeInfo`, `VariantError`), and `builder.rs` (`TypedWrite`, `Define*`, `Write*`, `StructWriter`, `UnionWriter`, `Byte`, `LIB_EMBEDDED`, `LIB_NAME_STD`, `STRICT_TYPES_LIB`, and `StrictType`/`StrictDumb` impls for all Rust, `amplify::num`, and `amplify::confined` types) into `../strict-types/src/`, implementing binary `StrictEncode`/`StrictDecode` over `WriteRaw`/`ReadRaw` on `Ident`..`LibName`, `Primitive`, `Sizing`, and `Variant`.
- Merge `Std` STL types and `StrictType` impls (`Bool`, `U1`–`U7`, `amplify::num::{u1..u7}`, and all 23 `amplify::confined::RestrictedCharSet`s) into `../strict-types/src/stl.rs`, and re-export all public traits, types, macros, and `derive` from `../strict-types/src/lib.rs`.

### ✓ Step 5: Migrate ../strict-types modules to v3.0 / amplify 5 and verify golden STL commitments
All targets and feature combinations in `../strict-types` compile cleanly against `../strict-encoding` and pass every test including `LIB_ID_STD` and `LIB_ID_STRICT_TYPES`.

- Update `../strict-types/src/typelib/transpile.rs` (`LibBuilder`, `StructBuilder`, `UnionBuilder`) to bound schema building on `StrictType` / `strict_build` instead of `StrictEncode` / `strict_encode`, and update manual `StrictEncode`/`StrictDecode` impls in `src/ast/encoding.rs` (`UnionVariants`) and `src/value/encode.rs` (`SerializedType`) to use `WriteRaw` and `ReadRaw`.
- Migrate `../strict-types/src/` from `amplify 4` / `strict_encoding 2.9` I/O & confinement paths (`amplify::confinement` -> `amplify::confined`, `StreamWriter`/`StreamReader` -> `amplify::io` / `StrictWriter` / `StrictReader`), configure `ascii-armor` with `default-features = false, features = ["base85"]` using a local `StrictArmor` bridge on `TypeLib`, `SymbolicSys`, and `TypeSystem`, and adapt `src/layout/{vesper,translate}.rs` so the `vesper` feature works without `strict_encoding 2.9` `Ident` conflicts.
- Update imports across `../strict-types/src/bin/{std-stl,strict-stl,strict-vesper}.rs`, `../strict-types/derive/tests/{dumb,type}.rs`, and `../strict-types/tests/{byte_str,dependencies,reflect}.rs`.
- Run `cargo test --manifest-path ../strict-types/Cargo.toml --no-default-features` and `cargo test --manifest-path ../strict-types/Cargo.toml --all-features --all-targets` to verify zero warnings and exact `LIB_ID_STD` and `LIB_ID_STRICT_TYPES` parity.

###   Step 6: Default bare crate attribute argument to crate in strict_encoding_derive and strict_types_derive
Both `strict_encoding_derive` and `strict_types_derive` accept bare `#[strict_type(..., crate)]` (and `#[strict_encoding(..., crate)]`) with a default path value of `crate`, while preserving `strict_encoding` / `strict_types` when `crate` is omitted and `crate = path` when explicitly provided.

- Update `ATTR_CRATE` in `rust/derive/src/params.rs` (`struct_container_rules`) from `ArgValueReq::required(ValueClass::Path)` to `ArgValueReq::Required { class: ValueClass::Path, default: Some(Value::from(parse_quote!(crate) as syn::Type)) }`.
- Update `ATTR_CRATE` in `../strict-types/derive/src/params.rs` (`base_container_rules`) identically to `ArgValueReq::Required { class: ValueClass::Path, default: Some(Value::from(parse_quote!(crate) as Type)) }`.
- Update crate-level attribute documentation and unit/integration tests in `rust/derive/src/lib.rs`, `rust/derive/tests/base.rs`, `rust/derive/README.md`, and `../strict-types/derive/src/lib.rs` to cover omitted `crate`, bare `crate`, explicit `crate = custom_path`, and invalid non-path `crate` values, and verify `cargo test -p strict_encoding_derive` and `cargo test --manifest-path ../strict-types/derive/Cargo.toml`.

###   Step 7: Replace crate = crate with bare crate across ../strict-types and verify workspaces
All internal `#[strict_type(...)]` attributes across `../strict-types/src/` use bare `crate` with zero `crate = crate` occurrences remaining, and both workspaces pass their test suites.

- Replace `crate = crate` with bare `crate` across all 19 files in `../strict-types/src/`: `src/ast/{encoding,id,path,ty}.rs`, `src/layout/{memory,vesper}.rs`, `src/stl.rs`, `src/typelib/{id,symbolic,type_lib}.rs`, `src/typesys/{id,iter,symbols,translate,type_sys}.rs`, `src/util.rs`, and `src/value/{mod,path,ston}.rs`.
- Verify zero remaining `crate = crate` or `crate=crate` matches across both `strict-encoding` and `../strict-types`.
- Run `cargo test --workspace --all-targets` in `strict-encoding` and `cargo test --manifest-path ../strict-types/Cargo.toml --no-default-features` plus `cargo test --manifest-path ../strict-types/Cargo.toml --all-features --all-targets` (including golden `.stl`/`.sta`/`.sty`/`.vesper` parity and clippy) to confirm zero warnings or regressions.