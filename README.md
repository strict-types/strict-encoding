# Strict encoding

[![Apache-2 licensed](https://img.shields.io/crates/l/strict_encoding)](./LICENSE)

#### Protobufs for functional programming

This is a set of libraries for deterministic binary serialization using
[strict types] &ndash; type system made with category theory which ensures
provable properties and bounds for the in-memory and serialized type
representation.

The development of the libraries is performed by
[UBIDECO Labs](https://ubideco.org), a part of [InDCS](https://indcs.org).

## Overview

Strict types is a formal notation for defining and serializing
[generalized algebraic data types (GADT)][gadt] in a deterministic
and confined way. It is developed with [type theory] in mind.

Strict Types are:

* __schema-based__ (with the schema being strict encoding notation),
* __semantic__, i.e. defines types not just as they are laid out in memory,
  but also depending on their meaning,
* __deterministic__, i.e. produces the same result for a given type,
* __portable__, i.e. can run on any hardware architecture and OS, including
  low-performant embedded systems,
* __confined__, i.e. provides guarantees and static analysis on a maximum size
  of the typed data,
* __formally verifiable__.

**Strict Encoding** is a set of libraries for serializing and deserializing data
types in deterministic, confined binary formats.

### v3.0 Architecture

Starting with v3.0, binary serialization, file persistence, and type-system introspection are
cleanly separated:

* **`strict_encoding`** (this repository): pure `no_std` and `no_alloc` (with optional `alloc`,
  `heapless`, and `std` features), `unsafe`-forbidden deterministic and confined binary
  serialization (`StrictEncode`, `StrictDecode`, `StrictSerialize`, `StrictDeserialize`, `MaxLen`,
  `StrictWriter`, `StrictReader`, `ConfinedWriter`, `ConfinedReader`, `ConfinedIo`, `WriteRaw`,
  `ReadRaw`, and `#[derive(StrictEncode, StrictDecode, StrictSerialize, StrictDeserialize)]`) with
  zero type-system AST or `serde` dependencies.
* **[`strict_files`](https://github.com/strict-types/strict-files)**: confined atomic file
  serialization and deserialization (`StrictFileSave`, `StrictFileLoad`) built on top of
  `strict_encoding`.
* **[`strict_types`](https://github.com/strict-types/strict-types)**: Strict Type System AST
  metadata (`Ident`, `TypeName`, `FieldName`, `VariantName`, `LibName`, `Primitive`, `Sizing`,
  `Variant`), `StrictType` and `StrictDumb` traits and derive macros, `Std` / `StrictTypes` STL
  schema building and introspection, semantic type commitments (`SemId`), value reflection, and
  `serde` integration.

![strict-encoding-box](https://user-images.githubusercontent.com/372034/209443924-add45986-d90c-42f9-bfaa-2fd2b0d50506.png)

## Libraries

| Language   | Source code      | Package                                                                                                   |
|------------|------------------|-----------------------------------------------------------------------------------------------------------|
| Rust       | [./rust](./rust) | [![crates.io](https://img.shields.io/crates/v/strict_encoding)](https://crates.io/crates/strict_encoding) |
| Python     | Planned          | n/a                                                                                                       |
| TypeScript | Planned          | n/a                                                                                                       |
| Swift      | Planned          | n/a                                                                                                       |
| Kotlin     | Planned          | n/a                                                                                                       |

## Contributing

[CONTRIBUTING.md](./CONTRIBUTING.md)

## License

The libraries are distributed on the terms of [Apache 2.0 license](LICENSE).

[strict types]: https://strict-types.org

[gadt]: https://en.wikipedia.org/wiki/Algebraic_data_type

[type theory]: https://en.wikipedia.org/wiki/Type_theory
