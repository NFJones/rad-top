# Repository Guidelines

## Project Structure & Module Organization

rad-top is a Rust 2024 binary package. [SPEC.md](SPEC.md) defines the user-visible
monitoring, data, and safety contracts. Keep `main.rs` thin.

| Path | Responsibility |
| --- | --- |
| `src/main.rs` | Command-line options and process exit. |
| `src/api.rs` | Read-only HTTP, configuration validation, per-scope polling. |
| `src/credentials.rs` | Local key lookup, hidden setup prompt and private storage. |
| `src/telemetry.rs` | Wire types, history windows, accounting, and health. |
| `src/app.rs` | Sampler scheduling, terminal lifecycle, and key handling. |
| `src/ui.rs` | Ratatui layout and plain-text renderer. |
| `src/demo.rs` | Deterministic synthetic workload; no server needed. |
| `src/*/tests.rs`, `tests/terminal.py` | Unit and buffer coverage, loopback HTTP fixtures, and PTY acceptance. |

Keep tightly coupled helpers together and split large modules at meaningful
behavioral boundaries, not arbitrary line counts. Wire test modules with Rust
`mod` declarations. Share fixtures only where consumers need them. Track
`Cargo.lock` and never edit or commit generated `target/` output.

## Build, Test, and Development Commands

- `just` / `just build-release`: locked release build. `just build`: debug build.
- `just run <args>` forwards arguments to the release binary; `just demo` runs
  the offline workload. `just install` uses Cargo's locked path install.
- `just check`: all targets and features. `just fmt`: apply rustfmt.
  `just fmt-check`: verify formatting. `just clippy`: deny warnings.
- `just test`: quiet locked Rust tests. `just test-terminal`: real PTY and HTTP
  tests with Python 3.11+. `just ci`: all checks. Bound test runs with GNU
  `timeout` (at least 120 seconds; allow longer for compilation).
- `just help` lists recipes; `just clean` removes Cargo build artifacts.

## Coding Style & Maintainability

Use standard rustfmt and `snake_case` names. Keep Linux and macOS clients
portable. Separate transport, clocks, domain state, and rendering. Prefer small
functions and explicit dependencies. Avoid production `unwrap` and `expect`
unless an invariant is documented. Include useful error context without exposing
server payloads. Explain contracts, accounting assumptions, and tricky edge
cases rather than narrating syntax. Update the README, SPEC, and tests alongside
behavior changes. Avoid speculative compatibility aliases.

## Validation Requirements

| Phase | Checks |
| --- | --- |
| Iteration | Focused `timeout 180s cargo test --locked --quiet <filter>` and relevant fixtures. |
| Final code | `just ci`, release build, demo, and affected installation checks. Report unavailable platform or live checks. |
| Documentation only | Verify links, examples, and recipe names. No automatic full build. |

Cover normal and error paths; fixes need a regression. Exercise changes at the
binary boundary: the fake server checks allowed reads and the PTY tests check
input, resizing and shell restoration. A timeout does not establish termination;
inspect the original process before starting another. For installation checks:

```sh
root=$(mktemp -d)
trap 'rm -rf -- "$root"' EXIT
CARGO_INSTALL_ROOT="$root" just install
RAD_TOP_BIN="$root/bin/rad-top" timeout 120s python3 -B tests/terminal.py
```

## Commit & Pull Request Requirements

Commit validated, task-owned changes in coherent units. Use a short imperative,
sentence-case subject and explain the rationale in the body. Keep unrelated
changes out. Report user-visible changes, validation results, and gaps.

## Security & Configuration Tips

Keep this a read-only API client. Never extract service credentials or use a
real account in fixtures. Keep real telemetry, API keys, `.env` files, and private
captures out of Git and diagnostics. Never add admin actions, inference calls,
or implicit network access in demo mode. Only use an explicitly authorized
endpoint and key for optional live checks. Do not change server configuration
to make a monitor test pass.
