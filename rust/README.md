# Strict encoding library

![Build](https://github.com/strict-types/strict-encoding/workflows/Build/badge.svg)
![Tests](https://github.com/strict-types/strict-encoding/workflows/Tests/badge.svg)
![Lints](https://github.com/strict-types/strict-encoding/workflows/Lints/badge.svg)
[![codecov](https://codecov.io/gh/strict-types/strict-encoding/branch/master/graph/badge.svg)](https://codecov.io/gh/strict-types/strict-encoding)

[![crates.io](https://img.shields.io/crates/v/strict_encoding)](https://crates.io/crates/strict_encoding)
[![Docs](https://docs.rs/strict_encoding/badge.svg)](https://docs.rs/strict_encoding)
[![unsafe forbidden](https://img.shields.io/badge/unsafe-forbidden-success.svg)](https://github.com/rust-secure-code/safety-dance/)
[![Apache-2 licensed](https://img.shields.io/crates/l/strict_encoding)](../LICENSE)

Deterministic and confined binary serialization for [strict types](https://strict-types.org)
and client-side-validation.

This crate is `no_std` and `no_alloc` by default (with optional `alloc`, `heapless`, and `std`
features), forbids `unsafe` code, and provides deterministic, platform-independent binary encoding
with static size confinement guarantees.

The development of the library is performed by [UBIDECO Labs](https://ubideco.org),
a part of [InDCS](https://indcs.org).

## Documentation

Detailed developer & API documentation for the library can be accessed at
<https://docs.rs/strict_encoding/>

## Usage

Add `strict_encoding` to the `[dependencies]` section of your `Cargo.toml`:

```toml
strict_encoding = "3.0"
```

The library defines the core binary serialization traits `StrictEncode` and `StrictDecode`, raw
confined I/O traits `WriteRaw` and `ReadRaw` (implemented by `StrictWriter`, `StrictReader`,
`ConfinedWriter`, `ConfinedReader`, and `ConfinedIo`), convenience traits `StrictSerialize` and
`StrictDeserialize` (for bounded slice, byte-vector, whole-stream, and framed-stream serialization
using trait-level `MaxLen`), and re-exports the `StrictEncode`, `StrictDecode`, `StrictSerialize`,
and `StrictDeserialize` derivation macros from [`strict_encoding_derive`].

### v3.0 Architectural Boundary

Starting in v3.0, `strict_encoding` is scoped strictly to deterministic confined binary
serialization with zero type-system AST or `serde` dependencies:

- **`strict_encoding`**: `StrictEncode`, `StrictDecode`, `StrictSerialize`, `StrictDeserialize`,
  `MaxLen`, `StrictWriter`, `StrictReader`, `WriteRaw`, `ReadRaw`, and
  `#[derive(StrictEncode, StrictDecode, StrictSerialize, StrictDeserialize)]`.
- **[`strict_files`]**: confined atomic file persistence (`StrictFileSave`, `StrictFileLoad`).
- **[`strict_types`]**: `StrictType`, `StrictDumb`, `#[derive(StrictDumb, StrictType)]`, type
  metadata (`Ident`, `TypeName`, `FieldName`, `VariantName`, `LibName`, `Primitive`, `Sizing`,
  `Variant`), `Std` / `StrictTypes` STL schema introspection, semantic commitments, and `serde`
  implementations.

Both derive crates share the `#[strict_type(...)]` attribute syntax, so downstream types deriving
`#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]` need no duplicate attributes, while
binary-only crates can derive `#[derive(StrictEncode, StrictDecode)]` without specifying `lib = ...`.

### Feature flags

- `derive` *(enabled by default)*: re-exports `StrictEncode`, `StrictDecode`, `StrictSerialize`,
  and `StrictDeserialize` derive macros from [`strict_encoding_derive`].
- `heapless`: enables `StrictEncode` and `StrictDecode` for `Confined` fixed-capacity `heapless`
  collections (`Vec`, `Deque`, `String`) without requiring an allocator.
- `alloc`: enables heap-allocated `Confined` collections (`Vec`, `VecDeque`, `BTreeSet`,
  `BTreeMap`, `String`), `ConfinedAscii`, `Box<T>`, `StrictWriter::in_memory`, and
  `to_strict_serialized` / `from_strict_serialized`.
- `std`: enables `alloc` plus standard library `std::io::Read` / `std::io::Write` stream and
  `Stdout` / `Stderr` helpers.
- `all`: enables `std`, `alloc`, `heapless`, and `derive`.

## Contributing

Contribution guidelines can be found in [CONTRIBUTING](../CONTRIBUTING.md).

## Licensing

The libraries are distributed on the terms of the Apache 2.0 open-source license.
See [LICENSE](../LICENSE) for details.

[`strict_encoding_derive`]: https://crates.io/crates/strict_encoding_derive
[`strict_files`]: https://crates.io/crates/strict_files
[`strict_types`]: https://crates.io/crates/strict_types
