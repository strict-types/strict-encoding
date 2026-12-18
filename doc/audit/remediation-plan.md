# Remediation Plan — `strict-encoding` (`v3.0.0-beta.1`)

- **Date:** 2026-12-18
- **Source Audit:** [audit-report.md](./audit-report.md)
- **Scope:** Complete remediation of all 15 findings (`F-01` through `F-15`) across `strict_encoding`, `strict_encoding_derive`, `strict_encoding_test`, workspace manifests, documentation, CI workflows, and fuzzing infrastructure.

---

## 1. Guiding Principles & Invariants

1. **Zero Canonical Wire-Format Breakage:** Every valid, canonical strict-encoded payload for primitives, `u1`–`u1024`, `i8`–`i1024`, `NonZeroU*`, tuples, `[T; LEN]` (`1..=65535`), `Option<T>`, `Box<T>`, `Confined` collections/strings, `RString`, and derived structs/enums/unions must serialize and deserialize to the exact same byte sequence before and after these changes.
2. **Memory & CPU Safety Without `unsafe`:** Maintain `#![forbid(unsafe_code)]` and `#![no_std]` (`alloc`) compatibility across the workspace while ensuring untrusted bytes cannot trigger unbounded CPU loops, unvalidated multi-megabyte preallocations, or infallible OOM aborts.
3. **Encode-Decode Symmetry:** Any value accepted by `StrictEncode` (modulo documented `#[strict_type(skip)]` transient state) must roundtrip cleanly through `StrictDecode`.
4. **Downstream `strict_types` (`v3.0.0-beta.1`) Compatibility:** Coordinate public error-enum and derive-macro refinements (`F-10`, `F-11`, `F-12`) with the sibling `../strict-types` workspace so `#[derive(StrictDumb, StrictType, StrictEncode, StrictDecode)]` and `LIB_ID_STD` / `LIB_ID_STRICT_TYPES` commitments remain 100% intact.

---

## 2. Findings-to-Phases Traceability Matrix

| Finding | Severity | Phase | Primary Files Modified | Verification Target |
| :--- | :--- | :--- | :--- | :--- |
| `F-01` | **High** | Phase 3 | `rust/src/embedded.rs`, `rust/src/traits.rs`, `rust/src/test.rs` | Compile-fail doctest for `[u8; 0]`; unit tests rejecting `Confined<Vec<()>>` / `VecDeque<PhantomData<u8>>` `len >= 1` on both encode & decode while preserving `SingleVariantEnum` (`size_of == 0`, 1 wire byte) |
| `F-02` | **High** | Phase 2 | `rust/src/traits.rs`, `rust/src/test.rs` | Unit tests verifying `write_raw_len` returns `Oversize` on `len > MAX_LEN` across `u8`, `u16`, `u24`, `u32` boundaries without truncation or `u24::with` panic |
| `F-03` | **High** | Phase 1 | `Cargo.toml`, `Cargo.lock`, `.github/workflows/build.yml` | Standalone build/test without `../confined` present; valid crates.io checksum in `Cargo.lock`; valid MSRV check |
| `F-04` | **Medium** | Phase 2 | `rust/src/traits.rs`, `rust/src/test.rs` | `u64`-based prefix-width dispatch + `usize::try_from` overflow tests + `wasm32` / `thumbv7em` target checks |
| `F-05` | **Medium** | Phase 2 | `rust/src/reader.rs`, `rust/src/writer.rs`, `rust/src/traits.rs`, `rust/src/embedded.rs` | Direct unit tests calling `read_raw::<4>(5)`, `write_raw::<4>(&[0; 5])`, `strict_decode_vec::<4>(r, 5)`, and `strict_encode_slice::<4>(&[0; 5], w)` |
| `F-06` | **Medium** | Phase 3 | `rust/src/traits.rs`, `rust/src/reader.rs`, `rust/src/embedded.rs` | Truncated stream tests with `LargeItem` (`> 64 KiB` in memory) verifying `0` preallocation before element read, fallible `try_reserve`, and `[u8; 65535]` stack-safe path |
| `F-07` | **Medium** | Phase 4 | `rust/src/traits.rs`, `rust/src/test.rs` | Pre-populated file survives intact when `strict_serialize_to_file::<MAX>` fails mid-stream due to `Oversize`; no leftover temp files |
| `F-08` | **Medium** | Phase 3 | `rust/src/embedded.rs`, `rust/src/test.rs`, `rust/derive/src/lib.rs` | Custom tracking `V` confirms `V::strict_decode` is not called when `BTreeMap` key is out-of-order or duplicated; `skip` + `Ord` contract documented |
| `F-09` | **Medium** | Phase 2 | `rust/src/traits.rs`, `rust/src/writer.rs`, `rust/src/reader.rs`, `rust/src/test.rs` | Custom `WriteRaw`/`ReadRaw` spy overriding `write_raw_len`/`read_raw_len` invoked through `&mut`, `StrictWriter`, `StrictReader`, `strict_write`, and `strict_read` |
| `F-10` | **Medium** | Phase 5 | `rust/derive/src/params.rs`, `rust/derive/src/derive_decode.rs`, `rust/derive/src/lib.rs`, `rust/derive/README.md` | Exact string equality assertions on `EnumTagNotKnown` / `UnionTagNotKnown` (bare ident and `rename = "..."`); crate path resolution docs |
| `F-11` | **Medium** | Phase 4 | `rust/src/error.rs`, `rust/src/traits.rs`, `rust/src/embedded.rs`, `rust/tests/no_std.rs` | Stream & field `Oversize` both yield `SerializeError::Confinement` / `DecodeError::Confinement`; `RString` yields `DecodeError::RString(InvalidRString)`; dead `ValueOutOfRange` removed |
| `F-12` | **Low** | Phase 5 | `rust/derive/src/params.rs`, `rust/derive/src/lib.rs`, `rust/derive/tests/base.rs` | Reject `tags` on structs and empty `Variant()` / `Variant {}`; generic `struct Pair<A, B>(A, B)` derives without manual struct-header bounds; no `const` loop in associated enums |
| `F-13` | **Low** | Phase 4 | `rust/src/lib.rs`, `rust/src/reader.rs`, `rust/src/writer.rs` | Re-export `StdIo`, `ConfinedIoError`, `ConfinedReader`, `ConfinedWriter`, `Cursor`; remove `ConfinedReaderOrWriter`; rustdoc warning on `StrictReader::counter` |
| `F-14` | **Low** | Phase 6 | `_typos.toml`, `.github/workflows/{build,test,lint,codecov}.yml`, `rust/fuzz/*` | `typos` catches intentional test typo and passes repo-wide; CI runs `no_std` tests and pinned actions; `cargo-fuzz` targets compile & run |
| `F-15` | **Low** | Phase 6 | `SECURITY.md`, `rust/derive/README.md`, `rust/test_helpers/{Cargo.toml,README.md}`, `rust/src/lib.rs` | `#![deny(dead_code, missing_docs)]` clean under `cargo doc --no-deps --all-features`; `cargo package --list` succeeds for all 3 crates |

---

## Phase 1: Unblock Standalone Builds, Lockfile & MSRV (`F-03`)

### Goal
Ensure the `strict-encoding` repository clones, builds, tests, and packages standalone without requiring sibling local directories (`../confined`) or non-existent Rust toolchains (`1.100.0`).

### Implementation Steps

1. **Publish / Resolve Upstream `confined` Dependency (`Cargo.toml:18-19`, `Cargo.lock:95-105`):**
   - Publish `confined v0.5.0-beta.2` (matching `amplify = "5.0.0-beta.4"`) to crates.io. *(If staging in a branch prior to crates.io publication, temporarily point `[patch.crates-io]` to a pinned public git commit `{ git = "https://github.com/rust-amplify/confined", rev = "<full-40-char-sha>" }`, and remove `[patch.crates-io]` entirely before tagging `v3.0.0-beta.1` / `v3.0.0`.)*
   - Delete lines 18–19 (`[patch.crates-io]` / `confined = { path = "../confined" }`) from `/Cargo.toml`.
   - Run `cargo update -p confined` so `Cargo.lock` records the crates.io registry `source` and SHA-256 `checksum`.

2. **Fix Placeholder `rust-version` (`Cargo.toml:11`, `.github/workflows/build.yml:73`):**
   - Replace `rust-version = "1.100.0"` in `/Cargo.toml` with the actual MSRV required by `const { assert!(...) }`, `core::error::Error` in `no_std` (`1.81.0+`), and `amplify 5.0.0-beta.4` (e.g., `1.85.0` — verify exact `rust-version` declared in `amplify 5.0.0-beta.4`).
   - Update `.github/workflows/build.yml:73` toolchain matrix from `1.100.0` to the verified MSRV.

### Verification
- Run `cargo check --workspace --all-targets` and `cargo test --workspace --all-features` with `../confined` inaccessible or via `--locked --offline` after fetching from crates.io.
- Run `cargo +<msrv> check --workspace --all-features` to confirm MSRV accuracy.

---

## Phase 2: Core Wire Confinement & Length-Codec Hardening (`F-02`, `F-04`, `F-05`, `F-09`)

### Goal
Make `WriteRaw`, `ReadRaw`, `StrictEncode::strict_encode_slice`, and `StrictDecode::strict_decode_vec` enforce `MAX_LEN` consistently across `16-bit`, `32-bit` (`wasm32`, `thumbv7em`), and `64-bit` targets, and ensure all wrapper types forward custom length codecs.

### Implementation Steps

1. **Harden `WriteRaw::write_raw_len` & `ReadRaw::read_raw_len` (`rust/src/traits.rs:48-60, 80-98`) [`F-02`, `F-04`]:**
   - Define shared `u64` width-threshold constants in `rust/src/traits.rs`:
     ```rust
     const U8_MAX: u64 = u8::MAX as u64;
     const U16_MAX: u64 = u16::MAX as u64;
     const U24_MAX: u64 = U24MAX as u64;
     const U32_MAX: u64 = u32::MAX as u64;
     ```
   - In `WriteRaw::write_raw_len<const MAX_LEN: usize>(&mut self, len: usize) -> Result<(), IoError>`:
     - Add compile-time assertion:
       ```rust
       const {
           assert!(
               (MAX_LEN as u128) <= (u64::MAX as u128),
               "confined collections larger than u64::MAX must not exist"
           );
       }
       ```
     - Enforce `len <= MAX_LEN` before casting:
       ```rust
       if len > MAX_LEN {
           return Err(ConfinedIoError::Oversize {
               count: len,
               max: MAX_LEN,
           }
           .into());
       }
       ```
     - Dispatch on `MAX_LEN as u64` (`0..=U8_MAX`, `..=U16_MAX`, `..=U24_MAX`, `..=U32_MAX`, `_`) so casts `len as u8`, `len as u16`, `u24::with(len as u32)`, `len as u32`, and `len as u64` are provably lossless and panic-free on all target pointer widths.
   - In `ReadRaw::read_raw_len<const MAX_LEN: usize>(&mut self) -> Result<usize, DecodeError>`:
     - Add the same `const { assert!((MAX_LEN as u128) <= (u64::MAX as u128), ...); }`.
     - Decode into `raw_len: u64` by matching on `MAX_LEN as u64`.
     - Convert via `usize::try_from(raw_len)`, returning `Err(confined::Error::Oversize { len: usize::MAX, max_len: MAX_LEN }.into())` if `raw_len` exceeds target `usize::MAX`.
     - Check `if len > MAX_LEN` and return `Err(confined::Error::Oversize { len, max_len: MAX_LEN }.into())`.
   - Document on `WriteRaw::write_raw_len` and `ReadRaw::read_raw_len` that portable wire schemas must specify fixed-width bounds (`u8::MAX as usize`, `u16::MAX as usize`, `U24MAX`, `u32::MAX as usize`, etc.) rather than architecture-dependent `usize::MAX` or `isize::MAX`.

2. **Enforce `const MAX_LEN: usize` Across Raw & Slice/Vec Methods [`F-05`]:**
   - `ConfinedWriter::write_raw<const MAX_LEN: usize>` (`rust/src/writer.rs:33`): check `let slice = bytes.as_ref(); if slice.len() > MAX_LEN { return Err(ConfinedIoError::Oversize { count: slice.len(), max: MAX_LEN }.into()); }` before `self.write_all(slice)`.
   - `ConfinedReader::read_raw<const MAX_LEN: usize>` (`rust/src/reader.rs:37`): check `if len > MAX_LEN { return Err(ConfinedIoError::Oversize { count: len, max: MAX_LEN }.into()); }` at the very top of the function before checking `self.remaining()` or allocating.
   - `StrictEncode::strict_encode_slice` (`rust/src/traits.rs:123`) and `u8::strict_encode_slice` (`rust/src/embedded.rs:126`): check `if slice.len() > MAX_LEN { return Err(ConfinedIoError::Oversize { count: slice.len(), max: MAX_LEN }.into()); }`.
   - `StrictDecode::strict_decode_vec` (`rust/src/traits.rs:157`) and `u8::strict_decode_vec` (`rust/src/embedded.rs:157`): check `if len > MAX_LEN { return Err(confined::Error::Oversize { len, max_len: MAX_LEN }.into()); }` first so both `u8` and generic `T` return identical `DecodeError::Confinement` errors on `MAX_LEN` overflow.

3. **Forward `write_raw_len` & `read_raw_len` in All Delegating Impls [`F-09`]:**
   - `impl<T: WriteRaw + ?Sized> WriteRaw for &mut T` (`rust/src/traits.rs:63-73`): forward `write_raw_len::<MAX_LEN>(len)`.
   - `impl<T: ReadRaw + ?Sized> ReadRaw for &mut T` (`rust/src/traits.rs:101-111`): forward `read_raw_len::<MAX_LEN>()`.
   - `impl<W: WriteRaw> WriteRaw for StrictWriter<W>` (`rust/src/writer.rs:96-106`): forward `write_raw_len::<MAX_LEN>(len)`.
   - `impl<R: ReadRaw> ReadRaw for StrictReader<R>` (`rust/src/reader.rs:111-121`): forward `read_raw_len::<MAX_LEN>()`.

### Verification
- Add unit tests in `rust/src/test.rs`:
  - `write_raw_len::<10>(11)` -> `Err` (`Oversize`); `write_raw_len::<255>(256)` -> `Err` (no wrap to `0`); `write_raw_len::<U24MAX>(U24MAX + 1)` -> `Err` (no panic in `u24::with`).
  - Direct calls to `read_raw::<4>(5)`, `write_raw::<4>(&[0u8; 5])`, `u16::strict_decode_vec::<4>(&mut r, 5)`, `u8::strict_decode_vec::<4>(&mut r, 5)`, and `u16::strict_encode_slice::<4>(&[1, 2, 3, 4, 5], w)` all fail with `Oversize` even when the outer stream `MAX` is `1024`.
  - Custom spy `WriteRaw`/`ReadRaw` overriding `write_raw_len` and `read_raw_len` increments a counter when called through `&mut spy`, `StrictWriter::with(spy)`, `StrictReader::with(spy)`, `val.strict_write(&mut spy)`, and `Val::strict_read(&mut spy)`.

---

## Phase 3: DoS Protection, Fallible Allocation & Collection Invariants (`F-01`, `F-06`, `F-08`)

### Goal
Eliminate unbounded CPU spinning on zero-wire-size elements, enforce non-empty fixed arrays (`1..=65535`), make sequence decoding OOM-safe and stack-safe, and reject invalid `BTreeMap` keys before decoding values.

### Implementation Steps

1. **Forbid Zero-Length Fixed Arrays `[T; 0]` (`rust/src/embedded.rs:319-337`) [`F-01`]:**
   - Update both `StrictEncode` and `StrictDecode` for `[T; LEN]` to:
     ```rust
     const {
         assert!(
             LEN > 0 && LEN <= u16::MAX as usize,
             "strict array length must be in 1..=u16::MAX"
         );
     }
     ```
   - `Array<T, LEN, REVERSE_STR>` delegates to `[T; LEN]`, inheriting the `LEN > 0` compile-time check automatically.

2. **Guard `strict_decode_vec` & `strict_encode_slice` Against Zero-Wire-Byte Elements (`rust/src/traits.rs:123-170`) [`F-01`]:**
   - Introduce private zero-cost counting adapters in `rust/src/traits.rs`:
     - `CountingReader<'a, R: ReadRaw + ?Sized> { inner: &'a mut R, bytes_read: usize }` implementing `ReadRaw` (adding `len` in `read_raw` and `LEN` in `read_raw_array`, while delegating `read_raw_len` only when custom overrides don't call `read_raw_array` — note: incrementing inside `read_raw` and `read_raw_array` plus tracking custom `read_raw_len` guarantees every wire read is counted).
     - `CountingWriter<W: WriteRaw> { inner: W, bytes_written: usize }` implementing `WriteRaw`.
   - In `StrictDecode::strict_decode_vec`: for each element decoded via `Self::strict_decode(&mut counting_reader)?`, verify `counting_reader.bytes_read > before`. If `0` bytes were consumed from the stream, abort immediately with `Err(DecodeError::DataIntegrityError(s!("zero-sized wire element is not allowed in variable-length collections")))`.
   - Symmetrically, in `StrictEncode::strict_encode_slice`: wrap `writer` in `CountingWriter` and if any element writes `0` wire bytes, return `Err(IoError::from_kind(ErrorKind::InvalidInput))` so `strict_encode` never emits a non-empty sequence of 0-wire-byte items that `strict_decode` would reject.
   - Preserve support for 0-memory-byte Rust types that *do* emit wire bytes (e.g., single-variant `#[repr(u8)] enum Marker { V = 1 }`, where `size_of::<Marker>() == 0` but `bytes_read == 1` per element).

3. **Fallible Chunked Reservations & Stack-Safe Large Byte Arrays (`rust/src/traits.rs:157-170`, `rust/src/reader.rs:66-70`, `rust/src/embedded.rs:150-154`) [`F-06`]:**
   - In `StrictDecode::strict_decode_vec`:
     - Define `const MAX_PREALLOC_BYTES: usize = 64 * 1024;`.
     - Compute per-chunk element count:
       - If `size_of::<Self>() == 0` -> `0` (Rust `Vec` of ZSTs needs no heap buffer; if it consumes `>= 1` wire byte per element like `Marker`, `col.push` is bounded by stream `remaining()` — still cap `try_reserve` or check `len` against `MAX_LEN`).
       - If `size_of::<Self>() > MAX_PREALLOC_BYTES` -> decode element `i` from `reader` **before** calling `col.try_reserve(1).map_err(|_| DecodeError::Io(IoError::from_kind(ErrorKind::OutOfMemory)))?` and `col.push(item)`, ensuring zero heap allocation occurs on truncated streams before valid element bytes are read.
       - If `1 <= size_of::<Self>() <= MAX_PREALLOC_BYTES` -> reserve in chunks of `chunk = (len - col.len()).min(MAX_PREALLOC_BYTES / size_of::<Self>())` using `col.try_reserve(chunk).map_err(|_| DecodeError::Io(IoError::from_kind(ErrorKind::OutOfMemory)))?` whenever `col.len() == col.capacity()`.
   - In `ConfinedReader::read_raw_array<const LEN: usize>` (`rust/src/reader.rs:66-70`):
     - Check `if LEN > self.remaining()` upfront (matching `read_raw`), returning `ConfinedIoError::Oversize` before touching the underlying reader.
   - In `u8::strict_decode_array<const LEN: usize>` (`rust/src/embedded.rs:150-154`):
     - Keep stack `reader.read_raw_array::<LEN>()` when `LEN <= 4096` (`4 KiB`, safe for `thumbv7em` embedded stacks).
     - When `LEN > 4096`, read via `let vec = reader.read_raw::<LEN>(LEN)?;` (which validates `remaining()` and allocates in fallible `64 KiB` heap chunks) and convert via `<[u8; LEN]>::try_from(vec)`.
   - Document wire-to-memory amplification considerations on `StrictDecode` (recommending `Box<LargeVariant>` on enums with skewed variant sizes and tight `MAX_LEN` bounds on collections containing skipped fields).

4. **Validate `BTreeSet` / `BTreeMap` Ordering & Uniqueness Before Decoding Values (`rust/src/embedded.rs:466-483, 499-517`) [`F-08`]:**
   - In `Confined<BTreeSet<T>>::strict_decode`:
     ```rust
     for _ in 0..len {
         let item = StrictDecode::strict_decode(reader)?;
         if let Some(last) = col.last() {
             match last.cmp(&item) {
                 core::cmp::Ordering::Greater => return Err(DecodeError::BrokenSetOrder),
                 core::cmp::Ordering::Equal => return Err(DecodeError::RepeatedSetValue),
                 core::cmp::Ordering::Less => {}
             }
         }
         col.insert(item);
     }
     ```
   - In `Confined<BTreeMap<K, V>>::strict_decode`:
     ```rust
     for _ in 0..len {
         let key = StrictDecode::strict_decode(reader)?;
         if let Some((last, _)) = col.last_key_value() {
             match last.cmp(&key) {
                 core::cmp::Ordering::Greater => return Err(DecodeError::BrokenMapOrder),
                 core::cmp::Ordering::Equal => return Err(DecodeError::RepeatedMapValue),
                 core::cmp::Ordering::Less => {}
             }
         }
         let val = StrictDecode::strict_decode(reader)?;
         col.insert(key, val);
     }
     ```
   - Document on `StrictEncode`, `StrictDecode`, and `#[strict_type(skip)]` (`rust/derive/src/lib.rs`, `rust/derive/README.md`) that `Ord`/`PartialOrd`/`Eq`/`PartialEq` on `BTreeSet` elements and `BTreeMap` keys **must not** inspect `#[strict_type(skip)]` fields.

### Verification
- Add compile-fail doctest in `rust/src/lib.rs` / `traits.rs` verifying `<[u8; 0]>::strict_decode` fails `const` evaluation.
- Add unit tests in `rust/src/test.rs`:
  - `Confined::<Vec<()>, 0, { u32::MAX as usize }>::strict_decode` on `[0xFF, 0xFF, 0xFF, 0xFF]` fails immediately on iteration `0` (`< 1 ms`) instead of spinning `4,294,967,295` times; empty `vec![]` (`[0, 0, 0, 0]`) still succeeds; non-empty `Confined::<Vec<()>, 0, 8>` also fails on `strict_encode`.
  - Single-variant `#[repr(u8)] enum One { Only = 7 }` (`size_of::<One>() == 0`, 1 wire byte) roundtrips cleanly inside `Confined<Vec<One>, 0, 8>`.
  - `[[u1024; 32]; 32]` (`128 KiB` element) inside `Confined<Vec<_>, 0, 1000>` on a 4-byte truncated payload `[0xE8, 0x03]` fails with `UnexpectedEof` before allocating a `128 KiB` element slot.
  - `[u8; 8192]` roundtrips via the chunked `LEN > 4096` path and fails immediately on truncated input.
  - `BTreeMap<u8, PoisonVal>` (where `PoisonVal::strict_decode` panics if called on the 2nd entry) returns `Err(DecodeError::BrokenMapOrder)` and `Err(DecodeError::RepeatedMapValue)` without ever invoking `PoisonVal::strict_decode` for the invalid entry.

---

## Phase 4: Error Model Unification, Atomic File Serialization & I/O Ergonomics (`F-07`, `F-11`, `F-13`)

### Goal
Make `SerializeError::Confinement` and `DecodeError::Confinement` consistent across stream-level and field-level confinement checks, preserve structured `InvalidRString` errors, make `strict_serialize_to_file` atomic on failure, and improve stream ergonomics.

### Implementation Steps

1. **Unify Confinement Errors & Clean Up `DecodeError` / `SerializeError` (`rust/src/error.rs`, `rust/src/traits.rs`, `rust/src/embedded.rs`) [`F-11`]:**
   - Verify via `grep` across `../strict-types` whether `DecodeError::ValueOutOfRange` is referenced anywhere. Remove the dead `DecodeError::ValueOutOfRange` variant (keeping `EnumTagNotKnown("u1".."u7", v)` for `u1`..`u7` so sub-byte integers maintain 100% error parity with `Std` STL `U1`..`U7`).
   - Add structured `RString` variant to `DecodeError`:
     ```rust
     /// restricted string data violate character set rules.\nDetails: {0}
     #[from]
     RString(InvalidRString),
     ```
     Update `RString::strict_decode` (`rust/src/embedded.rs:415`) from `.map_err(|e| DecodeError::DataIntegrityError(e.to_string()))` to `RString::try_from(bytes).map_err(DecodeError::from)`.
   - Replace automatic `#[from] Io(IoError)` on `DecodeError` and `SerializeError` with explicit `From<IoError>` implementations that inspect `ConfinedIoError::from_amplify_error(&err)`:
     ```rust
     impl From<IoError> for DecodeError {
         fn from(err: IoError) -> Self {
             match ConfinedIoError::from_amplify_error(&err) {
                 Some(ConfinedIoError::Oversize { count, max }) => {
                     Self::Confinement(confined::Error::Oversize { len: count, max_len: max })
                 }
                 Some(ConfinedIoError::Undersize { count, min }) => {
                     Self::Confinement(confined::Error::Undersize { len: count, min_len: min })
                 }
                 None => Self::Io(err),
             }
         }
     }
     ```
     (and identically for `impl From<IoError> for SerializeError`).
   - Unify `StrictSerialize` method return types (`rust/src/traits.rs:191-226`) so `strict_serialized_len` and `strict_serialize` also return `Result<_, SerializeError>` (converting `IoError` via `?` into `SerializeError::Confinement` or `SerializeError::Io`). Verify and update any call sites in `../strict-types` if needed.

2. **Atomic Temp-File Write in `StrictSerialize::strict_serialize_to_file` (`rust/src/traits.rs:214-225`) [`F-07`]:**
   - Instead of truncating `path` directly with `File::create(&path)`:
     - Resolve `parent = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."))`.
     - Create a unique sibling temporary file in `parent` using `OpenOptions::new().write(true).create_new(true)` (e.g., `.{file_name}.strict-tmp.{pid}.{atomic_counter}`, retrying on `ErrorKind::AlreadyExists`).
     - Wrap the temporary path in a small RAII `TempFileGuard` that removes `tmp_path` in `Drop` unless `.disarm()` is called.
     - Stream via `BufWriter::new(file)`, call `self.strict_serialize::<MAX>(&mut writer)?`, `writer.flush()?`, `writer.into_inner().map_err(|e| e.into_error())?.sync_all()?`, and `std::fs::rename(&tmp_path, path)?`, then `guard.disarm()`.
     - Document atomic replacement semantics (including symlink replacement behavior vs. using `strict_serialize` for special non-regular streams/pipes).

3. **I/O Re-exports, Alias Cleanup & `StrictReader::counter` Documentation (`rust/src/lib.rs`, `rust/src/reader.rs`, `rust/src/writer.rs`) [`F-13`]:**
   - In `rust/src/lib.rs`: re-export `amplify::io::{ConfinedIoError, ConfinedReader, ConfinedWriter, Cursor, ErrorKind, NullIo, ReadCounter, WriteCounter}` and `#[cfg(feature = "std")] pub use amplify::io::StdIo;` (plus `amplify::io::traits::{Read as RawRead, Write as RawWrite}` or `pub use amplify::io;`) so callers of `StrictWriter::stream` and `StrictReader::stream` do not need a direct `amplify` dependency.
   - In `rust/src/writer.rs:63-70`: delete `type ConfinedReaderOrWriter<W, const MAX: usize>` and write `StrictWriter<ConfinedWriter<W, 0, MAX>>` directly in `StrictWriter::stream`.
   - In `rust/src/reader.rs:88-94`: add explicit `# Warning` rustdoc on `StrictReader::counter` explaining that it reads an infinite stream of `0x00` bytes and therefore fails on `NonZeroU*`, `Confined`/`RString` with `MIN_LEN > 0`, and enums/unions without tag `0`, and only measures the `0`-tag branch of sum types.

### Verification
- Update `rust/tests/no_std.rs` and `rust/src/test.rs`:
  - Assert `packet.to_strict_serialized::<4>()` and `packet.strict_serialized_len::<4>()` return `Err(SerializeError::Confinement(confined::Error::Oversize { max_len: 4, .. }))`.
  - Assert `StrictReader::in_memory::<4>` / `strict_deserialize::<4>` overflow returns `Err(DecodeError::Confinement(confined::Error::Oversize { max_len: 4, .. }))`, whereas truncated streams still return `Err(DecodeError::Io(_))` with `ErrorKind::UnexpectedEof`.
  - Assert invalid `RString` bytes return `Err(DecodeError::RString(InvalidRString::InvalidChar(..)))`.
  - Test `strict_serialize_to_file::<64>(&path)` when `Blob` is `512` bytes: pre-existing valid file contents at `path` remain completely intact after the failed call, and zero `.strict-tmp.*` files remain in the directory.

---

## Phase 5: `strict_encoding_derive` Determinism & Validation Fixes (`F-10`, `F-12`)

### Goal
Ensure derived error payloads are 100% deterministic across compiler versions, align attribute and variant rules strictly with `strict_types`, infer generic trait bounds ergonomically, and eliminate redundant generated code.

### Implementation Steps

1. **Deterministic Type Names in Derived `DecodeError` (`rust/derive/src/params.rs`, `rust/derive/src/derive_decode.rs`) [`F-10`]:**
   - In `ContainerAttr` (`rust/derive/src/params.rs:164-167`), store `pub type_name: String`, populated in `extract_container_attr` from `#[strict_encoding(rename = "...")]`, falling back to `#[strict_type(rename = "...")]`, falling back to `item_ident.to_string()`.
   - In `rust/derive/src/derive_decode.rs:130, 198`, replace `::core::any::type_name::<Self>()` with `#type_name` (`&self.conf.type_name`), matching `"Option"` and `"u1"`..`"u7"` in `embedded.rs`.
   - Document `#[strict_encoding(crate = ...)]` vs. `#[strict_type(crate = ...)]` resolution order clearly in `rust/derive/src/lib.rs` and `rust/derive/README.md` (specifically noting that when `#[strict_type(crate = custom_types)]` points to a crate that does not re-export `strict_encoding`'s root traits, `#[strict_encoding(crate = strict_encoding)]` should be added).

2. **Forbid `tags` on Structs (`rust/derive/src/params.rs:47-60`, `rust/derive/tests/base.rs:84`) [`F-12.1`]:**
   - Remove `.arg(ATTR_TAGS, ArgValueReq::required(ValueClass::Ident))` from `struct_container_rules` and place it exclusively in `enum_container_rules`.
   - Remove `tags = order` from `struct Packet` in `rust/derive/tests/base.rs:84`.

3. **Reject Empty Tuple/Struct Enum Variants `Variant()` and `Variant {}` (`rust/derive/src/params.rs:486-494`, `derive_encode.rs:102-117`, `derive_decode.rs:144-159`) [`F-12.2`]:**
   - In `resolve_enum` (`EnumKind::Associated`), run `var.fields.validate_field_count(var.name.span(), "enum variant")?` unconditionally for all `ParsedFields::Named(_)` and `ParsedFields::Unnamed(_)` variants (allowing only `ParsedFields::Unit` for payload-less union variants, matching `strict_types`'s `1..=255` field requirement for tuple/struct variants).
   - Remove the dead empty-tuple/empty-struct arms in `derive_encode.rs` and `derive_decode.rs`, and move `Four()` / `Five {}` from `rust/derive/tests/base.rs:238-241` into negative unit tests in `rust/derive/src/lib.rs`.

4. **Infer Standard `where` Bounds on Generic Type Parameters (`rust/derive/src/params.rs`, `derive_encode.rs`, `derive_decode.rs`) [`F-12.3`]:**
   - Retain field `syn::Type` AST nodes in `NamedFieldInfo` and `UnnamedFieldInfo`.
   - Collect the set of generic type parameter `Ident`s declared on `self.generics` (excluding lifetimes and const generics).
   - Walk field/variant `syn::Type` trees (matching standard `#[derive]` / `serde` conventions so private field wrapper types are never leaked into public `where` clauses):
     - For `StrictEncode`: add `T: #crate_name::StrictEncode` for each generic type parameter `T` referenced directly (not solely behind `PhantomData<T>`) in non-skipped fields (unless the field is a reference `&'a T` where `&'a T: StrictEncode` already holds via `T: StrictEncode`, which `T: StrictEncode` satisfies cleanly!).
     - For `StrictDecode`: add `T: #crate_name::StrictDecode` for each generic type parameter `T` referenced in non-skipped fields, and `T: ::core::default::Default` for each generic type parameter `T` referenced in skipped fields.

5. **Remove Redundant `const_check` Loop on `Associated` Enums (`rust/derive/src/params.rs:239-242, 523-536`) [`F-12.4`]:**
   - Remove `const_check` from `ResolvedEnum::Associated` (and its emission in `derive_encode.rs:177` and `derive_decode.rs:192`), since `seen: [Option<&Ident>; 256]` already rejects duplicate custom/order tags at proc-macro expansion time with exact source spans. Keep `const_check` on `ResolvedEnum::Primitive` where discriminants can be arbitrary `const` expressions.

### Verification
- Run `cargo test -p strict_encoding_derive`:
  - Assert `DecodeError::EnumTagNotKnown(String::from("Variants"), 3)` and `DecodeError::UnionTagNotKnown(String::from("GenericPayload"), 0xFF)` (exact string equality, no module prefix).
  - Assert `#[strict_type(tags = order)] struct Bad(u8);`, `enum Bad { Empty() }`, and `enum Bad { Empty {} }` fail proc-macro expansion with clear diagnostics.
  - Assert `#[derive(StrictEncode, StrictDecode)] struct GenericPair<A, B>(A, #[strict_type(skip)] B);` compiles and roundtrips without manually writing bounds on the `struct` header, while `PhantomData<Marker>` fields do not force `Marker: StrictEncode` when `Marker` is unencoded.

---

## Phase 6: Documentation, Packaging, CI Hardening & Fuzzing (`F-14`, `F-15`)

### Goal
Bring rustdoc coverage to 100% under `#![deny(missing_docs)]`, fix repository documentation and crate packaging metadata, restore automated spellchecking and `no_std` test execution in CI, pin GitHub Actions, and establish continuous fuzzing harnesses.

### Implementation Steps

1. **Enable `#![deny(dead_code, missing_docs)]` & Complete Rustdoc (`rust/src/lib.rs`, `rust/src/{error,traits,writer,reader,embedded}.rs`, `rust/derive/src/lib.rs`) [`F-15.4`]:**
   - Uncomment `dead_code` and `missing_docs` in `rust/src/lib.rs:31-32` and add `missing_docs` to `#![deny(...)]` in `rust/derive/src/lib.rs:27-34`.
   - Write clear, concise rustdoc for the crate root (`rust/src/lib.rs`), `WriteRaw`, `ReadRaw`, `StrictEncode`, `StrictDecode`, `StrictSerialize`, `StrictDeserialize`, `DecodeRawLe`, `StrictWriter` + constructors, `StrictReader` + constructors, and `DecodeError` / `SerializeError` / `DeserializeError` + variants.

2. **Fix `SECURITY.md`, Badges & `strict_encoding_test` Packaging (`SECURITY.md`, `rust/derive/README.md`, `rust/test_helpers/{Cargo.toml,README.md}`) [`F-15.1`, `F-15.2`, `F-15.3`]:**
   - Update `SECURITY.md:17-31` to reference `MAINTAINERS.md` accurately and remove references to non-existent `MANIFEST.yml` and README YAML manifest blocks.
   - Replace `https://meritbadge.herokuapp.com/strict_encoding_derive` in `rust/derive/README.md:8` with `https://img.shields.io/crates/v/strict_encoding_derive`.
   - Create `rust/test_helpers/README.md` describing `strict_encoding_test` with a valid relative `[LICENSE](../../LICENSE)` link, and update `rust/test_helpers/Cargo.toml:13` to `readme = "README.md"`.

3. **Fix `_typos.toml` & Repository Typos (`_typos.toml`, `rust/derive/src/derive_{encode,decode}.rs`) [`F-14.1`]:**
   - Update `_typos.toml:12` from `"([a-z]+:)*[.~0-9A-Za-z-]+"` to `"([a-z]+:)+[.~0-9A-Za-z-]*"`.
   - Fix uncovered typos in `rust/derive/src/derive_{encode,decode}.rs` (`on a unit types` -> `on unit types`), plus any additional hits surfaced by `typos`.

4. **Harden GitHub Actions Workflows (`.github/workflows/{build,test,lint,codecov}.yml`) [`F-14.2`, `F-14.3`]:**
   - Add `permissions: contents: read` at the top level of all four workflow files.
   - Add `push` trigger (`branches: [master]`, `tags: ['v[0-9]+.*']`) to `.github/workflows/lint.yml`.
   - Add explicit `no_std` test execution steps in `.github/workflows/test.yml`:
     ```yaml
     - name: Test no_std core
       run: cargo test -p strict_encoding --no-default-features
     - name: Test no_std with derive
       run: cargo test -p strict_encoding --no-default-features --features derive
     ```
   - Pin all third-party GitHub Actions (`actions/checkout`, `dtolnay/rust-toolchain`, `crate-ci/typos`, `taiki-e/install-action`, `codecov/codecov-action`, `jetli/wasm-pack-action`) to full 40-character commit SHAs with inline version comments instead of mutable `@master` / floating tags.

5. **Add `cargo-fuzz` Adversarial & Canonical-Roundtrip Suite (`fuzz/`) [`F-14.3`]:**
   - Create `fuzz/Cargo.toml` (standalone `[workspace]` excluded from `rust/` crate packaging) with three `libfuzzer-sys` targets:
     1. `fuzz_primitives_and_strings`: fuzzes `StrictDeserialize::from_strict_serialized` across `bool`, `u1`..`u7`, `u24`..`u1024`, `NonZeroU*`, `Confined<String>`, `Confined<AsciiString>`, and `RString`, asserting canonical bijectivity (`from_strict_serialized(bytes) == Ok(val) => to_strict_serialized(&val) == bytes`).
     2. `fuzz_collections_and_maps`: fuzzes nested `Confined<Vec<...>>`, `VecDeque`, `BTreeSet`, and `BTreeMap` under tight `StrictReader` caps to verify absence of panics, OOM aborts, or non-canonical set/map acceptance, asserting `encode(decode(bytes)) == bytes`.
     3. `fuzz_derived_codecs`: fuzzes derived structs (with and without `skip`), `#[repr(u8)]` / `#[repr(u16)]` primitive enums, and `order` / `custom` associated unions.

### Final Workspace Verification Checklist
- `cargo test --workspace --all-targets --all-features`
- `cargo test -p strict_encoding --no-default-features`
- `cargo test -p strict_encoding --no-default-features --features derive`
- `cargo check -p strict_encoding --target thumbv7em-none-eabi --no-default-features --features derive`
- `cargo check -p strict_encoding --target wasm32-unknown-unknown --all-features`
- `cargo clippy --workspace --all-features --all-targets -- -D warnings`
- `cargo doc --workspace --all-features --no-deps` (with `RUSTDOCFLAGS="-D warnings"`)
- `cargo +nightly fmt --all -- --check`
- `cargo package --list -p strict_encoding && cargo package --list -p strict_encoding_derive && cargo package --list -p strict_encoding_test`
- Cross-check sibling workspace: `cargo test --manifest-path ../strict-types/Cargo.toml --all-features --all-targets`
