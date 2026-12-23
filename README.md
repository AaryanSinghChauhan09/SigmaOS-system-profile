# SigmaOS System Profile

Declarative whole-system configuration — a SigmaOS config system
`system.toml` that composes every component's config into one system
definition.

## Usage

```sh
sigmaos-system-profile --profile system.toml           # show resolved view
sigmaos-system-profile --profile system.toml --json    # JSON output
sigmaos-system-profile --profile system.toml --validate
sigmaos-system-profile --profile system.toml --list    # enabled components
sigmaos-system-profile --init                        # write default profile
```

## Profile format

```toml
name = "sigmaos-desktop"
version = "0.1.0"

[globals]
locale = "en_US.UTF-8"

[components.shell]
enabled = true
config = "~/.config/sigmaos/shell.toml"

[components.shell.options]
position = "top"
```

Leading `~/` config paths resolve against the current user's home directory.
The profile loader does not perform shell or environment-variable expansion.
Profile saves use a unique same-directory temporary file and atomic rename;
on Unix, the resulting profile is mode `0600`.

## Interconnectivity

- `sigmaos-config-system` — base config primitives
- `sigmaos-shell-config` — one of the composed components
- `sigmaos-update-system` — profile versioning aligns with rolling releases

## What's next

- Declared next milestone: Validate config path expansion and atomic profile replacement in CI, then integrate with installer component selection
- Harden edge cases, extend differential tests against the reference behavior, and wire the component into the ISO image / dependent suites.
- Agent entry points: `AGENTS.md` (rules), `STATUS.md` (current state + fleet connections), `COMPONENT.toml` (contract), `wiki/` (full docs).

## See Also

Related SigmaOS **general** repositories:

- [SigmaOS-ISO](https://github.com/AaryanSinghChauhan09/SigmaOS-ISO) — Build the SigmaOS live ISO from a manifest
- [SigmaOS-bottles](https://github.com/AaryanSinghChauhan09/SigmaOS-bottles) — Bottles
- [SigmaOS-firefox](https://github.com/AaryanSinghChauhan09/SigmaOS-firefox) — Browser component for SigmaOS
- [SigmaOS-build-system](https://github.com/AaryanSinghChauhan09/SigmaOS-build-system) — reproducible package build orchestration (sigma-build: sigpkg/deb/rpm/tarball) — SigmaOS package build system — build orchestration and packaging pipeline
- [SigmaOS-config-system](https://github.com/AaryanSinghChauhan09/SigmaOS-config-system) — SigmaOS declarative configuration system

## Depends on

- [SigmaOS-update-system](https://github.com/AaryanSinghChauhan09/SigmaOS-update-system) — SigmaOS rolling release update system — channel/pocket-based update manager
