# Security and Consistency Audit — `strict-encoding` (`v3.0.0-beta.1`)

- **Date:** 2026-12-18
- **Target Version:** `strict_encoding`, `strict_encoding_derive`, `strict_encoding_test` `v3.0.0-beta.1`
- **Companion Remediation Plan:** [remediation-plan.md](./remediation-plan.md)

---

## Executive Summary

This report presents a complete security and consistency audit of the `strict-encoding` workspace (`v3.0.0-beta.1`), covering all three workspace crates and repository infrastructure:

- `strict_encoding` (`rust/src/{lib,error,traits,writer,reader,embedded,test}.rs`, `rust/tests/no_std.rs`)
- `strict_encoding_derive` (`rust/derive/src/{lib,params,derive_encode,derive_decode}.rs`, `rust/derive/tests/base.rs`)
- `strict_encoding_test` (`rust/test_helpers/src/lib.rs`)
- Workspace manifests (`Cargo.toml`, `rust/Cargo.toml`, `rust/derive/Cargo.toml`, `rust/test_helpers/Cargo.toml`), `Cargo.lock`, GitHub Actions CI workflows, and security/developer documentation.

Overall, the `v3.0` refactoring achieves a clean architectural separation from `strict_types`: `#![forbid(unsafe_code)]` is enforced across all crates, `serde` and AST bloat are removed, primitive and enum tag decoding is strict and canonical, `BTreeSet`/`BTreeMap` enforce deterministic key ordering, and `ConfinedReader::read_raw` implements chunked (`64 KiB`) fallible reservations.

However, the audit identified **15 findings** (**3 High**, **8 Medium**, **4 Low**) spanning CPU/memory Denial-of-Service vectors on untrusted inputs, unchecked integer casts in public `WriteRaw`/`ReadRaw` length codecs, cross-architecture (`16-bit` / `32-bit` vs `64-bit`) wire-format divergence hazards, broken roundtrips when `Ord` interacts with `#[strict_type(skip)]`, unenforced `const MAX_LEN` trait contracts, error-model inconsistencies, proc-macro attribute collisions, and a build-breaking local `[patch.crates-io]` path.

| ID | Severity | Category | Component | Summary |
| :--- | :--- | :--- | :--- | :--- |
| `F-01` | **High** | Security (DoS) / Consistency | `rust/src/traits.rs`, `rust/src/embedded.rs` | Zero-wire-size elements (`()`, `PhantomData`, `[T; 0]`, ZST wrappers) in `Confined<Vec<T>>` / `VecDeque<T>` bypass stream byte confinement and cause up to `O(2^64)` CPU spin; `[T; 0]` also violates Strict Types array invariants |
| `F-02` | **High** | Security / Integrity | `rust/src/traits.rs` | `WriteRaw::write_raw_len` never validates `len <= MAX_LEN`, causing silent integer truncation, stream framing corruption, or runtime panic in `u24::with` |
| `F-03` | **High** | Build / Release | `Cargo.toml`, `Cargo.lock`, `.github/workflows/*` | Out-of-tree `[patch.crates-io] confined = { path = "../confined" }` (and placeholder `rust-version = "1.100.0"`) breaks standalone builds and GitHub Actions workflows |
| `F-04` | **Medium** | Portability / Security | `rust/src/traits.rs` | `write_raw_len` and `read_raw_len` cast wire lengths via `as usize` before bounds checks and diverge on `16-bit` / `32-bit` (`wasm32`, `thumbv7em`) vs `64-bit` targets when `usize`-dependent bounds are used |
| `F-05` | **Medium** | Security / API Contract | `rust/src/reader.rs`, `rust/src/writer.rs`, `rust/src/traits.rs` | `const MAX_LEN: usize` is completely ignored in `ConfinedReader::read_raw`, `ConfinedWriter::write_raw`, `strict_decode_vec`, and `strict_encode_slice` |
| `F-06` | **Medium** | Security (OOM DoS) | `rust/src/traits.rs`, `rust/src/embedded.rs`, `rust/src/reader.rs` | Infallible heap allocations in `strict_decode_vec` / `BTreeSet` / `BTreeMap`, eager preallocation for `size_of::<Self>() > 64 KiB`, large stack frames in `u8::strict_decode_array`, and wire-to-memory amplification abort on OOM |
| `F-07` | **Medium** | Data Safety | `rust/src/traits.rs` | `StrictSerialize::strict_serialize_to_file` truncates existing target files in-place before encoding, leaving corrupted partial files if `MAX` confinement fails |
| `F-08` | **Medium** | Consistency / DoS | `rust/src/embedded.rs` | `BTreeSet`/`BTreeMap` break encode-decode roundtrip if `Ord` inspects `#[strict_type(skip)]` fields; `BTreeMap::strict_decode` eagerly decodes `V` before validating `K` ordering/uniqueness |
| `F-09` | **Medium** | Consistency | `rust/src/traits.rs`, `rust/src/writer.rs`, `rust/src/reader.rs` | Blanket `&mut T`, `StrictWriter<W>`, and `StrictReader<R>` impls omit forwarding `write_raw_len` and `read_raw_len`, silently bypassing custom overrides |
| `F-10` | **Medium** | Consistency / Determinism | `rust/derive/src/derive_decode.rs`, `rust/derive/src/params.rs` | Derived `DecodeError` uses compiler-dependent `core::any::type_name::<Self>()` (breaking `Eq` determinism and leaking module paths); `#[strict_type(crate = ...)]` collides with `strict_types` |
| `F-11` | **Medium** | Consistency | `rust/src/error.rs`, `rust/src/traits.rs`, `rust/src/embedded.rs` | `SerializeError::Confinement` and `DecodeError::ValueOutOfRange` are unreachable/dead; confinement errors split inconsistently between `Io` and `Confinement`; `RString` errors are stringified |
| `F-12` | **Low** | Consistency (`derive`) | `rust/derive/src/params.rs` | `tags = ...` is silently accepted on structs with arbitrary invalid values; empty `Variant()` / `Variant {}` vs all-skipped variants have contradictory rules; generic types lack inferred `where` bounds; redundant `const` loop in unions |
| `F-13` | **Low** | Ergonomics / Footgun | `rust/src/reader.rs`, `rust/src/writer.rs`, `rust/src/lib.rs` | `StrictReader::counter` feeds `0x00` bytes without warning (failing on `NonZeroU*`, `MIN > 0`, and non-zero enums); `StdIo`/`ConfinedIoError` not re-exported; leftover `ConfinedReaderOrWriter` alias |
| `F-14` | **Low** | CI / Supply Chain | `_typos.toml`, `.github/workflows/*` | Broken regex in `_typos.toml` disables all spellchecking; `no_std` tests are never run in CI (`cargo check` only); unpinned GitHub Actions and missing `cargo-fuzz` suite |
| `F-15` | **Low** | Documentation / Packaging | `SECURITY.md`, `rust/derive/README.md`, `rust/test_helpers/Cargo.toml`, `rust/src/lib.rs` | `SECURITY.md` references non-existent `MAINTANERS.md` / `MANIFEST.yml`; dead `meritbadge.herokuapp.com` domain; wrong `readme` path in `strict_encoding_test`; `#![deny(missing_docs)]` disabled |

---

## High-Severity Security & Build Findings

### `F-01` [High]: Zero-Wire-Size Elements in Collections Bypass Stream Confinement (CPU Exhaustion DoS) & `[T; 0]` Invariant Violation

- **Affected Locations:**
  - `rust/src/traits.rs:157-170` (`StrictDecode::strict_decode_vec`)
  - `rust/src/traits.rs:180-188` (`StrictEncode` / `StrictDecode` for `PhantomData<T>`)
  - `rust/src/embedded.rs:278-286` (`StrictEncode` / `StrictDecode` for `()`)
  - `rust/src/embedded.rs:319-337` (`StrictEncode` / `StrictDecode` for `[T; LEN]`)
  - `rust/src/embedded.rs:430-451` (`Confined<Vec<T>, ...>` and `Confined<VecDeque<T>, ...>`)
- **Description & Mechanics:**
  In `StrictDecode::strict_decode_vec`:
  ```rust
  let max_prealloc = match size_of::<Self>() {
      0 => 0,
      sz => (64 * 1024 / sz).max(1),
  };
  let mut col = Vec::with_capacity(len.min(max_prealloc));
  for _ in 0..len {
      col.push(Self::strict_decode(reader)?);
  }
  ```
  Although `max_prealloc` avoids heap allocation when `size_of::<Self>() == 0`, several types implement `StrictDecode` while consuming **zero bytes** from `reader`: `()`, `PhantomData<T>`, `[T; 0]`, `Array<T, 0, _>`, `Box<()>`, tuples of zero-sized types `((),)`, and any derived struct wrapping them (e.g., `#[derive(StrictEncode, StrictDecode)] struct Marker(());`).
  Because `Self::strict_decode(reader)` reads `0` bytes per iteration, `ConfinedReader`'s byte counter never advances after reading the 4-byte or 8-byte length prefix.
- **Security & Consistency Impact:**
  1. **CPU Denial of Service:** If any protocol type uses `Confined<Vec<Z>, MIN, MAX>` or `Confined<VecDeque<Z>, MIN, MAX>` with a large `MAX` (e.g., `u32::MAX` or `u64::MAX`) where `Z` has a 0-byte wire encoding, an untrusted 4-byte or 8-byte input satisfies `StrictReader::<_, 0, 8>` confinement yet forces up to `4,294,967,295` (`2^32 - 1`) or `18,446,744,073,709,551,615` (`2^64 - 1`) loop iterations, hanging the validator/node thread indefinitely.
  2. **Type-System Inconsistency:** `strict_encoding_derive` explicitly forbids unit structs (`struct Unit;`) and all-skipped structs (`struct Skip { #[strict_type(skip)] a: u8 }`) to prevent zero-wire-size types, yet `struct Bypass(());`, `struct Bypass2(PhantomData<u8>);`, and `[u8; 0]` compile cleanly and produce 0-byte encodings. Furthermore, in `strict_types`, fixed-size arrays require `1..=65535` (`NonZeroU16`) elements, whereas `rust/src/embedded.rs:323, 333` only asserts `LEN <= u16::MAX as usize`, permitting `LEN == 0`.
- **Remediation:**
  1. Tighten `[T; LEN]` in `rust/src/embedded.rs:323, 333` to `const { assert!(LEN > 0 && LEN <= u16::MAX as usize, "strict array length must be in 1..=u16::MAX"); }`.
  2. Note that in-memory `size_of::<Self>() == 0` is *not* identical to 0 wire bytes (e.g., a single-variant `#[repr(u8)] enum One { Only = 1 }` has `size_of::<One>() == 0` in Rust but validly reads 1 tag byte from `reader`). Instead of banning all Rust ZSTs, detect zero-byte wire progress in `strict_decode_vec` (and symmetrically in `strict_encode_slice`) via a lightweight byte-counting wrapper over `ReadRaw`/`WriteRaw`, rejecting 0-wire-byte sequence elements on both encode and decode.

---

### `F-02` [High]: Unchecked `len` in `WriteRaw::write_raw_len` Causes Silent Integer Truncation, Framing Corruption, or Runtime Panic

- **Affected Location:** `rust/src/traits.rs:49-60` (`WriteRaw::write_raw_len`)
- **Description & Mechanics:**
  `WriteRaw` is a public trait re-exported at the crate root. Unlike `ReadRaw::read_raw_len` (which checks `if len > MAX_LEN` at `rust/src/traits.rs:90`), `WriteRaw::write_raw_len` performs **no bounds check** on `len`:
  ```rust
  fn write_raw_len<const MAX_LEN: usize>(&mut self, len: usize) -> Result<(), IoError> {
      match MAX_LEN {
          tiny if tiny <= u8::MAX as usize => self.write_raw_array((len as u8).to_le_bytes()),
          small if small <= u16::MAX as usize => self.write_raw_array((len as u16).to_le_bytes()),
          medium if medium <= U24MAX => {
              self.write_raw_array((u24::with(len as u32)).to_le_bytes())
          }
          large if large <= u32::MAX as usize => self.write_raw_array((len as u32).to_le_bytes()),
          huge if huge <= u64::MAX as usize => self.write_raw_array((len as u64).to_le_bytes()),
          _ => unreachable!("confined collections larger than u64::MAX must not exist"),
      }
  }
  ```
- **Security & Consistency Impact:**
  If any manual `StrictEncode` implementation or external caller (such as `strict_types` value encoding) passes `len > MAX_LEN`:
  - For `MAX_LEN <= 255` and `len = 256`: `len as u8` **silently wraps** to `0`, emitting length prefix `0x00` followed by 256 payload bytes — corrupting binary framing and causing downstream stream desynchronization.
  - For `MAX_LEN = 10` and `len = 20`: writes `0x14` without error, producing invalid strict-encoded output that fails `Oversize` on decode.
  - For `u16::MAX < MAX_LEN <= U24MAX`: if `len = 0x01_000_000`, `u24::with(len as u32)` **panics at runtime**; if `len = 0x1_0000_0001` on 64-bit, `len as u32` truncates to `1`, silently bypassing `u24::with`'s assertion and writing a bogus length prefix.
- **Remediation:**
  Validate `len <= MAX_LEN` at entry to `write_raw_len`, returning `Err(ConfinedIoError::Oversize { count: len, max: MAX_LEN }.into())` when `len > MAX_LEN`, and replace the runtime `unreachable!(...)` fallback in both `write_raw_len` and `read_raw_len` with a compile-time `const { assert!((MAX_LEN as u128) <= (u64::MAX as u128), "..."); }`.

---

### `F-03` [High]: Out-of-Tree `[patch.crates-io]` Path Breaks Standalone Builds & CI Workflows

- **Affected Locations:** `Cargo.toml:11, 18-19`, `Cargo.lock:95-105`, `.github/workflows/{build,test,lint,codecov}.yml`
- **Description & Mechanics:**
  `Cargo.toml` contains:
  ```toml
  [patch.crates-io]
  confined = { path = "../confined" }
  ```
  `Cargo.lock` likewise records `confined` (`0.5.0-beta.2`) as a local path dependency without a crates.io `source` or `checksum`, and `Cargo.toml:11` / `.github/workflows/build.yml:73` set a placeholder `rust-version = "1.100.0"`. None of the four GitHub Actions workflows check out `../confined`.
- **Impact:**
  Any standalone clone of `strict-encoding`, `cargo publish`, downstream git dependency, or GitHub Actions CI run fails immediately during Cargo manifest or MSRV resolution when `../confined` is absent.
- **Remediation:**
  Publish `confined 0.5.0-beta.2` to crates.io (or temporarily patch to a pinned public git revision during beta development), remove the local `../confined` path patch, regenerate `Cargo.lock`, and set `rust-version` to the actual supported MSRV before pushing/releasing.

---

## Medium-Severity Security, Determinism & Consistency Findings

### `F-04` [Medium]: Cross-Architecture (`16-bit` / `32-bit` vs `64-bit`) `usize` Truncation & Prefix-Width Divergence in `write_raw_len` / `read_raw_len`

- **Affected Location:** `rust/src/traits.rs:49-60, 81-98`
- **Description & Mechanics:**
  1. In `read_raw_len`, decoded lengths (`u24::to_u32()`, `u32`, `u64`) are cast via `as usize` **before** `if len > MAX_LEN`:
     ```rust
     medium if medium <= U24MAX => u24::decode_raw_le(self)?.to_u32() as usize,
     large if large <= u32::MAX as usize => u32::decode_raw_le(self)? as usize,
     huge if huge <= u64::MAX as usize => u64::decode_raw_le(self)? as usize,
     ```
     On 16-bit targets (`usize::BITS == 16`), `u32::MAX as usize` and `u64::MAX as usize` wrap to `0xFFFF`, altering match arm selection and truncating upper bits via `as usize` prior to `len > MAX_LEN`.
  2. On 32-bit targets (`wasm32-unknown-unknown` and `thumbv7em-none-eabi`, both explicitly targeted by this crate), `usize::MAX == u32::MAX as usize`, making the `huge` (`u64`) arm unreachable. If any downstream type uses a platform-sized bound such as `usize::MAX` or `isize::MAX`, **64-bit peers serialize an 8-byte `u64` length prefix while `wasm32` / 32-bit ARM peers serialize a 4-byte `u32` length prefix**, breaking deterministic consensus/client-side-validation compatibility.
- **Remediation:**
  Match on `MAX_LEN as u64` (comparing against `u8::MAX as u64`, `u16::MAX as u64`, `U24MAX as u64`, `u32::MAX as u64`, `u64::MAX`), convert decoded wire integers using `usize::try_from(raw_len)` — returning `Err(confined::Error::Oversize { len: usize::MAX, max_len: MAX_LEN }.into())` on overflow before checking `len > MAX_LEN` — and document that portable protocol definitions must never parameterize `MAX_LEN` by `usize::MAX` or `isize::MAX`.

---

### `F-05` [Medium]: Unenforced `const MAX_LEN: usize` Contract in `read_raw`, `write_raw`, `strict_decode_vec`, and `strict_encode_slice`

- **Affected Locations:**
  - `rust/src/reader.rs:37` (`ConfinedReader::read_raw<const MAX_LEN: usize>`)
  - `rust/src/writer.rs:33` (`ConfinedWriter::write_raw<const MAX_LEN: usize>`)
  - `rust/src/traits.rs:123` (`StrictEncode::strict_encode_slice<W, const MAX_LEN: usize>`)
  - `rust/src/traits.rs:157` (`StrictDecode::strict_decode_vec<const MAX_LEN: usize>`)
  - `rust/src/embedded.rs:126, 157` (`u8::strict_encode_slice`, `u8::strict_decode_vec`)
- **Description & Mechanics:**
  All of these methods accept `const MAX_LEN: usize` in their type signatures, implying per-operation confinement enforcement, yet **none of them ever check `len <= MAX_LEN`**. Bounds are only checked if a caller separately invokes `read_confined_len::<MIN_LEN, MAX_LEN>` beforehand. Direct callers of `ReadRaw::read_raw::<MAX_LEN>(len)`, `WriteRaw::write_raw::<MAX_LEN>(bytes)`, or `u8::strict_decode_vec::<MAX_LEN>(reader, len)` can read/write up to the outer stream's `MAX` even when `len > MAX_LEN`.
- **Remediation:**
  Enforce `len <= MAX_LEN` in `ConfinedReader::read_raw` and `StrictDecode::strict_decode_vec` (including `u8::strict_decode_vec`), and `bytes.as_ref().len() <= MAX_LEN` / `slice.len() <= MAX_LEN` in `ConfinedWriter::write_raw` and `StrictEncode::strict_encode_slice` (including `u8::strict_encode_slice`).

---

### `F-06` [Medium]: Infallible Heap Allocations, Large-Element Preallocation, Stack Pressure, and Sum-Type Memory Amplification Can Trigger OOM Abort

- **Affected Locations:** `rust/src/traits.rs:148-170`, `rust/src/embedded.rs:150-154, 469-517`, `rust/src/reader.rs:66-70`
- **Description & Mechanics:**
  1. **Fallible vs. Infallible Allocation Mismatch:** `ConfinedReader::read_raw` (`rust/src/reader.rs:47, 56`) uses `Vec::try_reserve_exact` / `Vec::try_reserve` to gracefully return `IoError::from_kind(ErrorKind::OutOfMemory)`. By contrast, `StrictDecode::strict_decode_vec` (`rust/src/traits.rs:165-168`) and `BTreeSet`/`BTreeMap` decoding use infallible `Vec::with_capacity` and `.push(...)`, aborting the entire process on OOM.
  2. **Preallocation Before Stream Validation for Large Types:** `(64 * 1024 / sz).max(1)` (`rust/src/traits.rs:163`) evaluates to `1` even when `size_of::<Self>()` is megabytes (e.g., `[[u1024; 128]; 128]`), allocating `size_of::<Self>()` on the heap *before* reading a single byte of the element from `reader`.
  3. **Wire-to-Memory Amplification:** For enums with a 1-byte unit variant and a large variant (e.g., `enum Item { Empty, Huge([u1024; 512]) }`, `size_of::<Item>() == 64 KiB`), or structs with large `#[strict_type(skip)]` fields, each `0x00` byte on the wire pushes a `64 KiB` element into `Vec<Item>`. A confined `64 KiB` wire payload expands into **4 GiB** of heap memory (`65,536x` amplification).
  4. **Stack Pressure on Embedded Targets:** `u8::strict_decode_array::<65535>` (`rust/src/embedded.rs:150`, `rust/src/reader.rs:67`) allocates `64 KiB` on the stack before checking `remaining()` (exceeding total SRAM on many `thumbv7em-none-eabi` microcontrollers), and nested `[[u8; 65535]; 65535]` passes `LEN <= u16::MAX` at both levels while requiring `4 GiB` of stack.
- **Remediation:**
  Replace `Vec::with_capacity` / `push` in `strict_decode_vec` with chunked fallible `try_reserve` (mapping failures to `ErrorKind::OutOfMemory`), set initial preallocation to `0` when `size_of::<Self>() > 64 * 1024` so allocation only occurs after an element is decoded, check `LEN <= self.remaining()` upfront in `ConfinedReader::read_raw_array`, route large `[u8; LEN]` (`LEN > 4096`) through chunked `read_raw`, and document sum-type memory amplification guidance (`Box<Huge>`).

---

### `F-07` [Medium]: Non-Atomic File Truncation in `StrictSerialize::strict_serialize_to_file`

- **Affected Location:** `rust/src/traits.rs:214-225`
- **Description & Mechanics:**
  `strict_serialize_to_file` calls `std::fs::File::create(path)?`, immediately truncating any existing file at `path` to 0 bytes before calling `self.strict_serialize::<MAX>(&mut writer)?`. If serialization fails mid-stream (e.g., when serialized output exceeds `MAX` after `BufWriter` has already flushed initial chunks), a **corrupted, partially written file** remains at `path`.
- **Remediation:**
  Write to a sibling temporary file in the target directory, `flush()` + `sync_all()`, and atomically `std::fs::rename` over `path`, removing the temporary file via an RAII guard on any error.

---

### `F-08` [Medium]: `BTreeSet` / `BTreeMap` Roundtrip Failure with `#[strict_type(skip)]` Keys & Eager Value Decoding Before Key Check

- **Affected Location:** `rust/src/embedded.rs:466-483, 499-517`
- **Description & Mechanics:**
  1. **Broken Roundtrip on Skipped Key Fields:** If a struct `K` derives `Ord` and `StrictEncode`/`StrictDecode` and contains a `#[strict_type(skip)]` field that participates in `Ord`, `Confined<BTreeSet<K>>` / `Confined<BTreeMap<K, V>>` encodes elements ordered by their in-memory skipped field values, but `strict_decode` resets skipped fields to `Default::default()`. Decoding valid output from `strict_encode` then fails with `DecodeError::BrokenSetOrder` / `BrokenMapOrder` or `RepeatedSetValue` / `RepeatedMapValue`.
  2. **Eager `V` Decoding Before `K` Validation:** In `BTreeMap::strict_decode` (`rust/src/embedded.rs:505-513`):
     ```rust
     let key = StrictDecode::strict_decode(reader)?;
     let val = StrictDecode::strict_decode(reader)?;
     if matches!(col.last_key_value(), Some((last, _)) if last > &key) {
         return Err(DecodeError::BrokenMapOrder);
     }
     if col.insert(key, val).is_some() {
         return Err(DecodeError::RepeatedMapValue);
     }
     ```
     When a hostile input contains an out-of-order or duplicate `key`, `strict_decode` still decodes `val` (which may be a large nested collection/tree) before rejecting `key`, and traverses the `BTreeMap` twice (`last_key_value` + `insert`).
- **Remediation:**
  Check `col.last_key_value()` via a single `last.cmp(&key)` **immediately after** decoding `key` and **before** decoding `val` (mapping `Ordering::Greater` -> `BrokenMapOrder` and `Ordering::Equal` -> `RepeatedMapValue`, and likewise `last.cmp(&item)` in `BTreeSet`). Document that `Ord`/`Eq` on `BTreeSet` elements and `BTreeMap` keys must not depend on `#[strict_type(skip)]` fields.

---

### `F-09` [Medium]: Wrapper Impls (`&mut T`, `StrictWriter`, `StrictReader`) Omit `write_raw_len` / `read_raw_len` Forwarding

- **Affected Locations:**
  - `rust/src/traits.rs:63-73` (`impl<T: WriteRaw> WriteRaw for &mut T`)
  - `rust/src/traits.rs:101-111` (`impl<T: ReadRaw> ReadRaw for &mut T`)
  - `rust/src/writer.rs:96-106` (`impl<W: WriteRaw> WriteRaw for StrictWriter<W>`)
  - `rust/src/reader.rs:111-121` (`impl<R: ReadRaw> ReadRaw for StrictReader<R>`)
- **Description & Mechanics:**
  All four delegating implementations forward `write_raw`/`write_raw_array` or `read_raw`/`read_raw_array`, but omit `write_raw_len` and `read_raw_len`. Because `StrictEncode::strict_write` wraps `writer` in `StrictWriter::with(writer)` and `StrictDecode::strict_read` wraps `reader` in `StrictReader::with(reader)`, any custom `WriteRaw` or `ReadRaw` implementation overriding `write_raw_len` or `read_raw_len` silently loses its custom behavior when passed by `&mut` or through `strict_write`/`strict_read`.
- **Remediation:**
  Forward `write_raw_len` in `impl<T: WriteRaw + ?Sized> WriteRaw for &mut T` and `impl<W: WriteRaw> WriteRaw for StrictWriter<W>`, and forward `read_raw_len` in `impl<T: ReadRaw + ?Sized> ReadRaw for &mut T` and `impl<R: ReadRaw> ReadRaw for StrictReader<R>`.

---

### `F-10` [Medium]: Non-Deterministic `core::any::type_name::<Self>()` in Derived `DecodeError` & `#[strict_type(crate = ...)]` Path Collision

- **Affected Locations:**
  - `rust/derive/src/derive_decode.rs:130, 198`
  - `rust/derive/src/params.rs:345-356`
- **Description & Mechanics:**
  1. **Unstable `type_name::<Self>()`:** Derived `StrictDecode` constructs `EnumTagNotKnown` and `UnionTagNotKnown` using `::core::any::type_name::<Self>()`. Rust's standard library explicitly documents that `type_name` output is unspecified and may change across compiler releases. This breaks deterministic `PartialEq`/`Eq` comparisons on `DecodeError`, leaks internal crate/module paths into user-facing error strings, ignores `#[strict_type(rename = "...")]`, and is inconsistent with `rust/src/embedded.rs:103, 273` (which uses bare type names `"u1"`..`"u7"` and `"Option"`).
  2. **Crate Override Collision:** In `extract_container_attr` (`rust/derive/src/params.rs:351-354`), `strict_encoding_derive` falls back to `#[strict_type(crate = ...)]` whenever `#[strict_encoding(crate = ...)]` is absent. If a downstream crate derives `#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]` and specifies `#[strict_type(lib = "...", crate = custom_strict_types)]` (where `custom_strict_types` does not re-export `strict_encoding` items), `strict_encoding_derive` emits `custom_strict_types::WriteRaw` / `ReadRaw` and fails to compile unless the user adds `#[strict_encoding(crate = strict_encoding)]`.
- **Remediation:**
  Use the deterministic container type name (`#[strict_encoding(rename = "...")]` / `#[strict_type(rename = "...")]` if present, otherwise `ident.to_string()`) in `derive_decode.rs`, and explicitly document the `#[strict_encoding(crate = ...)]` vs. `#[strict_type(crate = ...)]` precedence rule in `rust/derive/src/lib.rs` and `rust/derive/README.md`.

---

### `F-11` [Medium]: Dead Error Variants & Split Confinement Error Semantics Across `DecodeError` and `SerializeError`

- **Affected Locations:** `rust/src/error.rs:32-99`, `rust/src/traits.rs:191-226`, `rust/src/embedded.rs:103, 415`
- **Description & Mechanics:**
  1. **Unreachable `SerializeError::Confinement`:** `to_strict_serialized::<MAX>()` uses `ConfinedWriter<Vec<u8>, 0, MAX>`. Exceeding `MAX` during `strict_encode` returns `SerializeError::Io(IoError)` (wrapping `ConfinedIoError::Oversize`), while `into_confined()` only checks `count >= MIN` (`0`), which cannot fail. Thus `SerializeError::Confinement` and `From<UnfinishedIoError<S>>` (`rust/src/error.rs:97-99`) are **unreachable** in `StrictSerialize` — callers matching on `SerializeError::Confinement` miss confinement violations.
  2. **Asymmetric Confinement Errors on Decode:** Field-level length checks return `DecodeError::Confinement(confined::Error::Oversize)`, whereas stream-level `StrictReader::<_, 0, MAX>` violations return `DecodeError::Io(IoError)` wrapping `ConfinedIoError::Oversize`.
  3. **Inconsistent `StrictSerialize` Signatures:** `strict_serialized_len` and `strict_serialize` return `Result<_, IoError>`, whereas `to_strict_serialized` and `strict_serialize_to_file` return `Result<_, SerializeError>`.
  4. **Dead `ValueOutOfRange` & Untyped `RString` Error:** `DecodeError::ValueOutOfRange` (`rust/src/error.rs:72`) is never constructed anywhere (`u1`..`u7` out-of-range values emit `EnumTagNotKnown("u1".."u7", v)` at `embedded.rs:103` for parity with `Std` STL `U1`..`U7`). Meanwhile, `RString::strict_decode` (`embedded.rs:415`) heap-formats `InvalidRString` via `.to_string()` into `DecodeError::DataIntegrityError(String)` despite `InvalidRString` being publicly re-exported in `rust/src/lib.rs:54` and `Utf8`/`Ascii` having structured variants.
- **Remediation:**
  Map `ConfinedIoError::{Oversize, Undersize}` via `ConfinedIoError::from_amplify_error(&err)` into `SerializeError::Confinement` and `DecodeError::Confinement`, unify `StrictSerialize` return types on `SerializeError`, add `#[from] RString(InvalidRString)` to `DecodeError`, and remove dead `DecodeError::ValueOutOfRange` (after verifying no downstream `strict_types` usages).

---

## Low-Severity Ergonomics, Proc-Macro & CI/Documentation Findings

### `F-12` [Low]: Proc-Macro Validation Inconsistencies & Missing Generic Trait Bounds in `strict_encoding_derive`

- **Affected Location:** `rust/derive/src/params.rs:47-60, 366-376, 486-494, 523-536, 582-586`
- **Details:**
  1. **`tags` Accepted on Structs Without Validation (`params.rs:53`):** `struct_container_rules` registers `ATTR_TAGS`, so `#[strict_type(tags = order)]` (present in `rust/derive/tests/base.rs:84`) or even invalid values like `#[strict_type(tags = bogus)]` are silently accepted and ignored on structs. Move `.arg(ATTR_TAGS, ...)` exclusively into `enum_container_rules`.
  2. **Contradictory Empty vs. All-Skipped Variant Rules (`params.rs:486-494`, `582-586`):** In associated enums, `Empty()` (`Fields::Unnamed` with 0 fields) and `Empty {}` (`Fields::Named` with 0 fields) bypass `validate_field_count` and encode as 1-byte tag-only variants, whereas `Skipped(#[strict_type(skip)] u8)` (also 0 wire fields + 1-byte tag) is rejected. Furthermore, `Empty()` and `Empty {}` conflict with `strict_types`'s `1..=255` field requirement when co-deriving `StrictType`, and an enum composed solely of `Empty()` / `Empty {}` is misclassified as `EnumKind::Associated` instead of failing validation.
  3. **No Inferred `where` Bounds on Generic Type Parameters (`params.rs:366-376`):** `impl_trait` does not infer `T: StrictEncode`, `T: StrictDecode`, or `T: Default` predicates on generic type parameters, forcing users to place serialization bounds on struct/enum definitions directly.
  4. **Redundant `const` Check on `Associated` Enums (`params.rs:523-536`):** Tag uniqueness for `Associated` enums is already proven at proc-macro expansion time via `seen: [Option<&Ident>; 256]` (`lines 508-518`), making the emitted `O(N^2)` `const _: () = { ... };` block inside both `strict_encode` and `strict_decode` redundant.

---

### `F-13` [Low]: Undocumented `StrictReader::counter` Footgun & Missing I/O Adapter Re-exports

- **Affected Locations:** `rust/src/reader.rs:88-94`, `rust/src/writer.rs:63-70`, `rust/src/lib.rs:54-60`
- **Details:**
  1. `StrictReader::counter::<MAX>()` wraps `ConfinedReader::zeros()` (an infinite stream of `0x00` bytes). Decoding any type containing `NonZeroU*`, `Confined`/`RString` with `MIN_LEN > 0`, or an enum without tag `0` **always fails with an error**, and `Option<T>`/unions only measure the `0`-tag branch. Add explicit rustdoc warnings on `StrictReader::counter`.
  2. `StrictWriter::stream` and `StrictReader::stream` bound on `amplify::io::traits::{Write, Read}`, but `amplify::io::{StdIo, ConfinedIoError, ConfinedReader, ConfinedWriter, Cursor}` are not re-exported from `strict_encoding`, forcing `std` stream callers to depend directly on `amplify`.
  3. `rust/src/writer.rs:70` defines a misnamed private alias `type ConfinedReaderOrWriter<W, const MAX: usize> = ConfinedWriter<W, 0, MAX>;`.

---

### `F-14` [Low]: Disabled Typo Checker Regex, Missing `no_std` Runtime CI Tests, Unpinned Actions & Missing Fuzz Suite

- **Affected Locations:** `_typos.toml:10-13`, `.github/workflows/{build,test,lint,codecov}.yml`
- **Details:**
  1. **Broken `_typos.toml` Regex:** `extend-ignore-re = ["([a-z]+:)*[.~0-9A-Za-z-]+"]` uses `*` instead of `+` on `([a-z]+:)*`, matching every plain ASCII word in the repository and effectively disabling `crate-ci/typos` (masking typos in `SECURITY.md:18`, `derive_encode.rs:39`, and `derive_decode.rs:85`). Change `*` to `+`: `"([a-z]+:)+[.~0-9A-Za-z-]*"`.
  2. **Missing `no_std` Test Execution in CI:** `.github/workflows/test.yml` only runs `cargo test --workspace --all-features`. `cargo test -p strict_encoding --no-default-features` and `cargo test -p strict_encoding --no-default-features --features derive` are never executed in CI (`build.yml` only runs `cargo check`).
  3. **CI Supply-Chain Hardening & Fuzzing:** `lint.yml` does not run on `push` to `master`; workflows omit `permissions: contents: read` and reference mutable branches (`crate-ci/typos@master`, `dtolnay/rust-toolchain@master`, `taiki-e/install-action@cargo-llvm-cov`). Additionally, adding `cargo-fuzz` targets for collection/string/enum roundtrips and hostile inputs is strongly recommended before the final `3.0.0` release.

---

### `F-15` [Low]: Documentation, Badge Domain & Crate Packaging Inconsistencies

- **Affected Locations:** `SECURITY.md:17-31`, `rust/derive/README.md:8`, `rust/test_helpers/Cargo.toml:13`, `rust/src/lib.rs:31-32`
- **Details:**
  1. `SECURITY.md` instructs vulnerability reporters to consult `"MAINTANERS.md"` (typo for `MAINTAINERS.md`) and `"MANIFEST.yml, with the latter also included in the README.md as a manifest block"` — neither `MANIFEST.yml` nor a manifest block in `README.md` exists.
  2. `rust/derive/README.md:8` links to `https://meritbadge.herokuapp.com/strict_encoding_derive` (a defunct Heroku service susceptible to dangling-app takeover); replace with `https://img.shields.io/crates/v/strict_encoding_derive` (matching `rust/README.md:8`).
  3. `rust/test_helpers/Cargo.toml:13` sets `readme = "../README.md"`, pointing to `strict_encoding`'s README (whose relative `[LICENSE](../LICENSE)` link breaks when packaged from `rust/test_helpers/`).
  4. `rust/src/lib.rs:31-32` comments out `dead_code` and `missing_docs` denials, leaving public traits (`WriteRaw`, `ReadRaw`, `StrictEncode`, `StrictDecode`, `StrictSerialize`, `StrictDeserialize`, `DecodeRawLe`) and error types without rustdoc documentation.

---

## Positive Security Strengths Observed

- **Zero `unsafe` Code:** `#![forbid(unsafe_code)]` is strictly enforced across `strict_encoding`, `strict_encoding_derive`, `strict_encoding_test`, and integration tests, including `StrictDumb`-free `[T; LEN]` array decoding.
- **Canonical Wire Validation:** `bool` (`0`/`1` only), `u1`–`u7`, `NonZeroU8`–`NonZeroU128`, `Option<T>`, `BTreeSet` strict ordering/uniqueness, `BTreeMap` strict key ordering/uniqueness, and trailing-byte checks (`DataNotEntirelyConsumed`) prevent non-canonical malleability.
- **Compile-Time Enum Tag Soundness:** `#[derive(StrictEncode, StrictDecode)]` validates primitive `#[repr(...)]` enum discriminants via `u128` `const` assertions (catching negative signed discriminants like `-1i8`, `> 255` overflow discriminants like `256u16`/`257u16` that would otherwise truncate to `0`/`1`, and duplicate discriminants at compile time).
- **Chunked Stream Reading:** `ConfinedReader::read_raw` checks `len > self.remaining()` upfront and allocates in `64 KiB` fallible chunks (`try_reserve`), preventing single-allocation OOM panics on truncated byte-vector streams.

---

## Recommended Remediation Roadmap

See [remediation-plan.md](./remediation-plan.md) for the complete, step-by-step implementation and verification plan across all 15 findings:

1. **Phase 1 — Release & Standalone Build Unblocking (`F-03`):** Publish `confined`, remove `[patch.crates-io]`, regenerate `Cargo.lock`, and set the real workspace MSRV.
2. **Phase 2 — Core Wire Confinement & Length-Codec Hardening (`F-02`, `F-04`, `F-05`, `F-09`):** Validate `len <= MAX_LEN` across all `WriteRaw`/`ReadRaw` and slice/vec codecs, fix cross-architecture `u64`/`usize` handling, and forward `write_raw_len`/`read_raw_len` in wrapper impls.
3. **Phase 3 — DoS, Memory-Safety & Collection Invariants (`F-01`, `F-06`, `F-08`):** Forbid `[T; 0]`, reject 0-wire-byte sequence elements symmetrically on encode and decode, switch `strict_decode_vec` to fallible chunked `try_reserve`, bound stack usage in `u8::strict_decode_array`, and validate `BTreeMap` key ordering/uniqueness before decoding values.
4. **Phase 4 — Error Model Unification, Atomic File I/O & Ergonomics (`F-07`, `F-11`, `F-13`):** Unify stream and field confinement errors under `Confinement`, surface structured `InvalidRString`, make `strict_serialize_to_file` atomic via temp-file rename, re-export `amplify::io` stream types, and document `StrictReader::counter` caveats.
5. **Phase 5 — `strict_encoding_derive` Determinism & Validation (`F-10`, `F-12`):** Replace `type_name::<Self>()` with deterministic container names, forbid `tags` on structs and empty `Variant()`/`Variant {}` variants, infer generic parameter trait bounds, and drop redundant associated-enum `const` loops.
6. **Phase 6 — Documentation, Packaging, CI Hardening & Fuzzing (`F-14`, `F-15`):** Enable `#![deny(dead_code, missing_docs)]` with full rustdoc, fix `_typos.toml` and existing typos, update `SECURITY.md` and crate READMEs, add `no_std` test execution and SHA-pinned GitHub Actions in CI, and add `cargo-fuzz` targets.
