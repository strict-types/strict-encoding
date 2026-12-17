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

This crate is `no_std`-compatible (requiring `alloc`), forbids `unsafe` code, and provides
deterministic, platform-independent binary encoding with static size confinement guarantees.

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

The library defines core traits [`StrictType`], [`StrictDumb`], [`StrictEncode`], and
[`StrictDecode`] (plus convenience traits [`StrictSerialize`] and [`StrictDeserialize`] for
bounded byte-vector, stream, and file serialization), along with derivation macros re-exported
from [`strict_encoding_derive`].

### Feature flags

- `derive` *(enabled by default)*: re-exports `StrictDumb`, `StrictType`, `StrictEncode`, and
  `StrictDecode` derive macros.
- `std`: enables standard library `Read` / `Write` stream and file serialization helpers.
- `serde`: implements `serde::Serialize` and `serde::Deserialize` for strict metadata and
  restricted string types.
- `all`: enables `std`, `derive`, and `serde`.

## Contributing

Contribution guidelines can be found in [CONTRIBUTING](../CONTRIBUTING.md).

## Licensing

The libraries are distributed on the terms of the Apache 2.0 open-source license.
See [LICENSE](../LICENSE) for details.

[`strict_encoding_derive`]: https://crates.io/crates/strict_encoding_derive
