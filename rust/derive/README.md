# Strict encoding derivation macros

![Build](https://github.com/strict-types/strict-encoding/workflows/Build/badge.svg)
![Tests](https://github.com/strict-types/strict-encoding/workflows/Tests/badge.svg)
![Lints](https://github.com/strict-types/strict-encoding/workflows/Lints/badge.svg)
[![codecov](https://codecov.io/gh/strict-types/strict-encoding/branch/master/graph/badge.svg)](https://codecov.io/gh/strict-types/strict-encoding)

[![crates.io](https://img.shields.io/crates/v/strict_encoding_derive)](https://crates.io/crates/strict_encoding_derive)
[![Docs](https://docs.rs/strict_encoding_derive/badge.svg)](https://docs.rs/strict_encoding_derive)
[![unsafe forbidden](https://img.shields.io/badge/unsafe-forbidden-success.svg)](https://github.com/rust-secure-code/safety-dance/)
[![Apache-2 licensed](https://img.shields.io/crates/l/strict_encoding_derive)](../../LICENSE)

Procedural derivation macros for deterministic, confined binary serialization in
[`strict_encoding`].

The development of the library is supported by
[UBIDECO Labs](https://ubideco.org).

## Documentation

Detailed developer & API documentation for the library can be accessed
at <https://docs.rs/strict_encoding_derive/>

## Usage

To use the library, reference [`strict_encoding`] in the `[dependencies]` section of your
`Cargo.toml` (`derive` is enabled by default):

```toml
strict_encoding = "3.0"
```

This crate exports the binary serialization derivation macros `StrictEncode`, `StrictDecode`,
`StrictSerialize`, and `StrictDeserialize` (generating direct implementations over `WriteRaw`,
`ReadRaw`, and `MaxLen`). Type-system introspection and dummy-value derivation macros (`StrictType`
and `StrictDumb`) live in [`strict_types`] starting in v3.0.

### Attributes

Both `#[strict_type(...)]` and `#[strict_encoding(...)]` are supported so types deriving
`StrictDumb`, `StrictType`, `StrictEncode`, `StrictDecode`, `StrictSerialize`, and
`StrictDeserialize` share a single attribute:

- **Container level**:
  - `crate` / `crate = ...`: defaults to `strict_encoding` when omitted, or `crate` when passed
    without `= ...`. `#[strict_encoding(crate = ...)]` takes precedence over
    `#[strict_type(crate = ...)]`; if `#[strict_type(crate = custom_types)]` points to a crate that
    does not re-export `strict_encoding`'s root traits, add
    `#[strict_encoding(crate = strict_encoding)]`.
  - `max_len = ...`: required when deriving `StrictSerialize` or `StrictDeserialize`; sets
    `type MaxLen = MaxLen<...>` (accepts a `usize` integer literal, constant path, or `const`
    expression) and checks compile-time agreement between serialization and deserialization bounds.
  - `tags = repr | order | custom`: required for enums when deriving `StrictEncode` or
    `StrictDecode`, and rejected on structs.
  - `rename = "..."`: overrides the deterministic type name reported in `EnumTagNotKnown` /
    `UnionTagNotKnown` (`#[strict_encoding(rename = "...")]` takes precedence over
    `#[strict_type(rename = "...")]`, falling back to the bare Rust identifier).
  - Type-system arguments `lib = ...`, `dumb = ...`, `into_u8`, and `try_from_u8` are accepted as
    optional ignored parameters.
- **Variant level**: `tag = ...` (`u8` integer literal; `rename = "..."` and `dumb` accepted and
  ignored). Tuple and struct variants must have `1..=255` non-skipped fields; use unit variants for
  payload-less union tags.
- **Field level**: `skip` (omits the field on encode and initializes via `Default::default()` on
  decode; `rename = "..."` on named fields and `dumb = ...` accepted and ignored). `Ord`/`Eq` on
  `BTreeSet` elements and `BTreeMap` keys must not depend on `skip` fields.

## Contributing

Contribution guidelines can be found in [CONTRIBUTING](../../CONTRIBUTING.md).

## Licensing

The libraries are distributed on the terms of the Apache 2.0 open-source license.
See [LICENSE](../../LICENSE) for details.

[`strict_encoding`]: https://crates.io/crates/strict_encoding
[`strict_types`]: https://crates.io/crates/strict_types
