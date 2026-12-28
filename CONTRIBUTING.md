# Contributing to CartoCraft

Thank you for your interest in contributing to **CartoCraft**! This project is committed to remaining **100% free, open-source (`MIT OR Apache-2.0`), privacy-respecting, and clean-room engineered**.

All human contributors and AI-assisted contributions must strictly adhere to the rules in this document and in [AGENTS.md](./AGENTS.md).

---

## 1. Clean-Room Intellectual Property & Copyright Policy (Mandatory)

To protect CartoCraft and all of its contributors from copyright or trademark infringement:

1. **Zero Copied Source Code or Assets:** Never copy, paste, or mechanically translate source code, shaders, binary assets, icons, fonts, or UI templates from proprietary or incompatible-license software. All algorithms must be original implementations or rely strictly on permissively licensed open-source crates (`MIT`, `Apache-2.0`, `BSD-2/3-Clause`, `ISC`, `Zlib`, `CC0`).
2. **No Third-Party Trademarks in Identifiers or Branding:** Do not name crates, structs, formats, UI elements, or modules after third-party commercial products. When implementing optional user-data import/export bridges (e.g., Universal VTT `.dd2vtt` interchange), use generic descriptive identifiers (such as `uvtt` / `interchange`) and include only clean-room parsing logic — never ship proprietary assets, schemas, or copyrighted sample files in the repository.
3. **Asset Licensing:** Any starter icons, textures, fonts, or sample maps committed to this repository MUST be explicitly licensed under **CC0 1.0**, **MIT**, **Apache-2.0**, or **SIL OFL 1.1** (for fonts) and documented in `NOTICE` / `ASSETS_LICENSE.md`.

---

## 2. Privacy & Zero-Telemetry Policy

Contributions MUST preserve CartoCraft's strict privacy invariants:

- **No Telemetry or Analytics:** Never add usage tracking, crash-reporting beacons, third-party SDKs, advertising hooks, or tracking cookies.
- **No Unsolicited Network Calls:** Applications must function 100% offline. Any optional network feature (such as self-hosted VTT networking or user-initiated URL loading) must be explicitly user-triggered and clearly bounded.
- **Self-Contained Assets:** Never load fonts, scripts, icons, or stylesheets from external CDNs at runtime.

---

## 3. Development Workflow

### Branching & Commits
- Fork the repository and create a descriptive branch from `main` (`feat/<scope>`, `fix/<scope>`, `refactor/<scope>`, `docs/<scope>`).
- Use **Conventional Commits**:
  - `feat(core-geom): add Eggers Euclidean distance transform`
  - `fix(core-history): preserve generation invariants on branched redo`
  - `perf(core-assets): stream pack index entries via memmap2`
  - `docs(roadmap): mark Phase 1 vertical slice milestones complete`

### Rust Code Standards
- **Formatting:** Always run `cargo fmt --all` before committing.
- **Linting:** Zero warnings allowed under `cargo clippy --workspace --all-targets -- -D warnings`.
- **Memory Safety:** `#![forbid(unsafe_code)]` is enforced on all pure-Rust `core-*` crates. If `unsafe` is ever required for a low-level FFI or memory-mapping wrapper, it must live in an isolated, documented module with a `// SAFETY:` invariant proof reviewed by a maintainer.
- **Error Handling:** Never use `.unwrap()`, `.expect()`, or `panic!()` in non-test library or application code. Use strongly-typed errors (`thiserror`) in `core-*` crates and structured error propagation in `apps/*`.
- **WASM Compatibility:** All `core-*` crates and `cartocraft` must compile cleanly for `wasm32-unknown-unknown` (guarding native-only filesystem/threading paths cleanly behind `#[cfg(not(target_arch = "wasm32"))]`).
- **Mutation Invariant:** Every user-facing document or canvas mutation must flow through `core-history` so Undo/Redo and Snapshots remain 100% consistent.

---

## 4. Testing & Pull Request Checklist

Before opening a Pull Request, verify every item below:

- [ ] `cargo fmt --all -- --check` passes.
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` passes with zero warnings.
- [ ] `cargo test --workspace` passes (including unit tests and property tests for any new geometry, history, or format code).
- [ ] `cargo check --target wasm32-unknown-unknown --workspace` passes.
- [ ] New public types, traits, and functions include clear `///` rustdoc comments.
- [ ] No third-party copyrighted code, proprietary test fixtures, credentials, or personal paths are present in the diff.
- [ ] Performance-sensitive changes (rendering, asset indexing, visibility sweep, polygon booleans) include a test or benchmark verifying no startup or frame-time regression.

---

## 5. Licensing of Contributions

By submitting a Pull Request, you agree that your contribution is your original work (or properly licensed under compatible open-source terms) and that it will be dual-licensed under **`MIT OR Apache-2.0`** as specified in [LICENSE-MIT](./LICENSE-MIT) and [LICENSE-APACHE](./LICENSE-APACHE).
