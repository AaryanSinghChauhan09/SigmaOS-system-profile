# SigmaOS-system-profile Component Wiki

Declarative whole-system profile composing all component configs

## Overview

SigmaOS-system-profile is a SigmaOS component. **Kind:** system · **Category:** sigmaos

**Provides:** `system_profile`, `component_resolver`

**Depends on:** `sigmaos-config-system` `sigmaos-shell-config` `sigmaos-update-system`

**License:** GPL-3.0-or-later · **Maturity:** Alpha

**Test evidence:** Existing profile tests cover resolution and validation; home-path and atomic-save changes await CI validation

## Engineering principles

SigmaOS components follow fleet-wide rules: single responsibility,
fail-fast errors, secure defaults, SOLID/GRASP, DRY/KISS/YAGNI,
AAA + FIRST testing, SigmaOS identity only, GPL-3.0-or-later, and
`#![forbid(unsafe_code)]` outside kernel/driver modules.

## Development & verification

Run the build/test/lint gates before committing:

```sh
cargo build
cargo test
cargo clippy -- -D warnings
cargo fmt --check
```

See `AGENTS.md` and `COMPONENT.toml` for the full contract and agent rules.

## Roadmap

**Next milestone:** Validate config path expansion and atomic profile replacement in CI, then integrate with installer component selection

## See Also

- [Home](Home.md)
- [SigmaOS connector](https://github.com/AaryanSinghChauhan09/SigmaOS) — fleet registry and hub

---

*This page summarizes registry metadata; implementation details are established from the component repository's source, CI, and release evidence.*
