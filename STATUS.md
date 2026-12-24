# SigmaOS-system-profile — Status, Connections & AI Agent Development Rules

> **Last Inspected:** 2026-12-08 | **Component ID:** `sigmaos-system-profile` | **License:** `GPL-3.0-or-later`

## 1. Current Working Status

- **Description:** Declarative whole-system profile composing all component configs
- **Working State:** **Implemented & Tested**
- **Component Metadata:** Name `sigmaos-system-profile` · Version `0.1.0` · Kind `system` · Category `sigmaos`
- **Declared Maturity:** `Stable` | **Active Registry (`COMPONENTS-ACTIVE.toml`):** No
- **Test Evidence:** 6 unit tests covering profile resolution and validation
- **Next Milestone:** Integration with installer component selection
- **Primary Language & Build:** `Rust` (`Cargo.toml`)
- **Codebase Footprint:** 3 source file(s), 1071 non-empty LOC, 0 dedicated test file(s), Unit/Inline Tests: Yes
- **Rust Safety Guard:** Yes (`#![forbid(unsafe_code)]` present)
- **Cargo Crates:** `clap`, `directories`, `env_logger`, `log`, `serde`, `serde_json`, `thiserror`, `toml`
- **CI Workflows:** `rust-validation.yml`
- **Git State:** Branch `main` · Remote `https://github.com/AaryanSinghChauhan09/SigmaOS-system-profile.git` · Last Commit: `a262b27 (2026-12-07) Fix state paths per XDG/FHS: .local/state for mutable state, expand ~ paths` · Dirty Paths: 2

## 2. Connection Status (SigmaOS Fleet Interconnectivity)

- **Provides:** system_profile, component_resolver
- **Consolidation / Suite Status:** Standalone (not part of a consolidated suite in `CONSOLIDATION.toml`)
- **Fleet Control Plane (`SigmaOS`):** `tools-sigmaos.sh` Present · `AGENTS.md` Present · `COMPONENTS.toml` Registered
- **GitHub Wiki Staging (`wiki/`):** Present & Clean
- **Reverse Dependents (0):** None
- **Declared Dependencies (3, 0 unresolved):**
- `sigmaos-config-system` -> Resolved to sibling `SigmaOS-config-system` (Maturity: `Unspecified`, LOC: 1452)
- `sigmaos-shell-config` -> Resolved to sibling `SigmaOS-shell-config` (Maturity: `Unspecified`, LOC: 494)
- `sigmaos-update-system` -> Resolved to sibling `SigmaOS-update-system` (Maturity: `Stable`, LOC: 1106)

## 3. AI Agent Rules for Future Development

### 3.1 Core SigmaOS Engineering Rules (Mandatory)

- **No Demo & No Stub:** Every scaffold or placeholder must be upgraded to real, tested, production-ready code. Never leave `todo!()`, `unimplemented!()`, or dummy outputs.
- **SigmaOS Identity Only:** Shipped code, comments, UI strings, and docs must carry SigmaOS identity only — never reference upstream/external project names in shipped code or UI.
- **Verification Gate:** Before marking any change done:
  - Enforce `#![forbid(unsafe_code)]` in crate root (`src/lib.rs` / `src/main.rs`).
  - Run `cargo fmt --all -- --check`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo build`, and `cargo test`.
- **Testing Standard (AAA + FIRST):** Write Fast, Isolated, Repeatable, Self-Validating, Timely tests using Arrange-Act-Assert, including deterministic failure-path tests.
- **Security & Git Hygiene:** Single `main` branch (feature branches only for tested work, merged after tests pass). Never commit secrets/keys/tokens; use env vars or SigmaOS secret manager. Maintain `GPL-3.0-or-later` licensing and SOLID/DRY/KISS/YAGNI principles.
- **Registry Sync:** Keep `COMPONENT.toml` truthful and run `make verify` in `SigmaOS` when changing `[contract]` `provides` or `depends_on`.

### 3.2 Domain-Specific Rules (Developer Tools, CLI, VCS, Testing & Documentation)

Architectural and reliability patterns inspired by mature open-source components in this domain:

- **Comparable Open-Source Inspirations:** ripgrep & fd (parallel traversal & zero-alloc streaming); git & Jujutsu (content-addressed history & clean CLI UX); cargo-nextest & git-cliff (structured test/changelog automation).

- Provide fast startup, deterministic exit codes, and both human-readable and `--json` machine-readable output.
- Stream large files/directories incrementally without loading unbounded buffers into RAM.
- Follow Unix composability: read stdin/write stdout cleanly, errors to stderr, no unexpected side effects.
- Test CLI flag parsing, invalid arguments, and non-zero exit codes using AAA unit/integration tests.

## 4. Future Development Plan (Open-Source Inspired Roadmap)

### 4.1 Immediate Actions (Stabilize & Verify)

- [ ] Deliver declared next milestone: Integration with installer component selection.

### 4.2 Architecture & Feature Roadmap (Developer Tools, CLI, VCS, Testing & Documentation)

1. Standardize `--json` + human CLI output, deterministic exit codes, and streaming zero-alloc I/O (ripgrep/git-cliff pattern).
2. Add comprehensive CLI integration tests covering invalid flags, stdin/stdout pipes, and non-zero failure paths.
3. Publish shell completions, manpages, and clean `wiki/` documentation.

<!-- sigmaos-whats-next:begin -->

## What's next

- **Declared maturity:** `Beta`
- **Next milestone:** Validate config path expansion and atomic profile replacement in CI, then integrate with installer component selection
- **Test evidence:** cargo test: 27 tests cover profile load/save/resolve/validate/fallbacks/doctor; rust-validation CI green (run 51389214321); clippy/fmt clean
- Declared next milestone: Validate config path expansion and atomic profile replacement in CI, then integrate with installer component selection
- Harden edge cases, extend differential tests against the reference behavior, and wire the component into the ISO image / dependent suites.
- Agent entry points: `AGENTS.md` (rules), `STATUS.md` (current state + fleet connections), `COMPONENT.toml` (contract), `wiki/` (full docs).

<!-- sigmaos-whats-next:end -->
