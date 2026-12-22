# rad-top

A read-only Rust and Ratatui terminal monitor for Radiance. See what is loaded,
which card has the least room, and whether requests are waiting, without opening
a browser or giving the monitor access to Docker, GPUs, or the host filesystem
of the inference server. It polls the dashboard API once per second.

## Quick start

Use a current stable Rust toolchain (edition 2024), a native build toolchain
including CMake for the TLS dependencies, and `just`. From this directory:

```sh
just demo                         # synthetic, no network or key required
just install                      # locked release build, normally ~/.cargo/bin
rad-top --help
rad-top --save-key                # once per user, hidden terminal prompt
rad-top                           # reuse the saved key on subsequent runs
```

Enter an **existing, authorized** Radiance API key, not an Open WebUI password.
On Linux and macOS, `--save-key` stores it in plaintext in a private file
(`0600`) at `~/.config/rad-top/radiance.key`, or under `$XDG_CONFIG_HOME/rad-top/`
when set to an absolute path. The `rad-top` directory must be private (`0700`).
Run `--save-key` again to replace it or `rad-top --forget-key` to remove it.
Neither operation contacts Radiance, validates the key with it, or revokes it.

`--key-file` (or `RAD_TOP_KEY_FILE`) takes priority over `RADIANCE_API_KEY`,
then the saved key. Automatic lookup only applies to `http://127.0.0.1:8000/`,
not another port, hostname or path. Never put a key on the command line.
The default URL is `http://127.0.0.1:8000`; pass a server root, not `/v1`.
For remote use, choose HTTPS or a trusted SSH tunnel:

```sh
# Keep this running in a separate terminal on your workstation.
ssh -N -L 18000:127.0.0.1:8000 user@server
# Use the forwarded port with your locally supplied key.
rad-top --url http://127.0.0.1:18000 --key-file "$HOME/.config/rad-top/radiance.key"
```

`RAD_TOP_URL` and `RAD_TOP_KEY_FILE` set defaults for those flags. Use
`rad-top --once` to print a snapshot without taking over the terminal, or
`rad-top --demo --once` for a sample. `--ascii` replaces Unicode graphics;
`--no-color` or `NO_COLOR` disables color. There is no daemon to install.

## Reading the screen

Example, abbreviated synthetic data:

```text
 rad-top  WAITING  DEMO   Radiance 2.12.1   up 2h 14m   0.2s ago
 1 active   1 waiting   1 resident   1 parked   4 cold   0 failed
 ! qwen4 waiting for GPU space
 CAPACITY  ------------------------------------  used / total    headroom
 GPU 0  #########.  29.6/ 31.9 GiB   2.3 free  94% busy   256W  71C
 GPU 1  #########.  29.4/ 31.9 GiB   2.5 free  91% busy   250W  69C
 HOST   #######...  68.0/ 96.0 GiB  28.0 free  Radiance pinned budget
 MODELS  ------------------------------------------------  memory in GiB
   MODEL               STATE         GPU0   GPU1   HOST   ACTIVE  WAIT  TOK/S
 > mistral-nano        decode        25.3   25.3   48.0      1/4     0  134.0
   qwen4               parked         3.0    3.0   20.0        0     1      -
 Pool background -> mistral-nano   [mistral-nano / qwen4]
 KV 340.0k / 907.1k now, 1700.0k max   Prefix 98%   Draft 64%
 TTFT p50 0.80s   12 completed   Preemptions 0   Drops 0 tok/s
```

Use **120×32** for the full breakdown or **80×24** for the compact view.
The model list scrolls with selection. The view follows active work by default.

| Key | Action |
| --- | --- |
| `↑` / `↓` or `k` / `j` | Select a model and keep its detail strip in view. This never pins a model on the server. |
| `a` | Follow active work again. |
| `←` / `→` or `h` / `l` | Move the two-card window on larger systems. |
| `p` | Cycle virtual routing pools. |
| `Space` | Pause or resume automatic sampling. |
| `r` | Refresh once, including while paused, or retry a refused scope. |
| `?` / `Esc` | Toggle / close help. |
| `q` / `Ctrl-C` | Quit and restore the terminal. |

- **Capacity** uses each card's own free and total VRAM. In the wide view,
  models, hardware queues, and unattributed memory explain the used portion.
  Busy and memory-busy are utilization, not allocation. A parked model may still
  hold memory. Host is Radiance's pinned-memory budget, **not** system RAM.
- **Model rows** show per-card and host holdings, active requests against the
  reported cap, waits, and decode tokens/s. Pool routes are separate and can
  change. The monitor does not predict whether an unloaded model will fit.
- **Selected model** shows decode and prefill trends, KV tokens used / current
  capacity / potential maximum, prefix hits, draft acceptance, and median time
  to first token (TTFT) for recent completions. KV is part of an allocation,
  not extra VRAM. Expert tier counts are units, not bytes. See [SPEC.md](SPEC.md).

### If something looks wrong

`401` means check your key, `403` means check monitoring permissions. Restart
after changing the key. A working `/health` alone doesn't grant `/history`.
`STALE` preserves the last fleet snapshot, not a live reading. `DEGRADED` can
mean a single failed model, missing pool discovery, or a missing model sample;
other rows remain useful. A dash means unavailable, not zero. Check the URL,
TLS trust, and Radiance version if telemetry is unavailable. Use `--demo` to
distinguish a terminal problem from a server problem.

## Development

`just help` lists the recipes. `just` builds release, `just build` builds debug,
`just run --demo --once` forwards arguments, `just test` runs Rust tests, and
`just ci` adds formatting, checks, strict Clippy, and real terminal and mock API
tests. The latter require Python 3.11+ on Unix. Install `rustfmt`, `clippy`, and
GNU `timeout` (on macOS, add GNU coreutils' `gnubin` directory to PATH).
`just install` respects `CARGO_INSTALL_ROOT`; when Cargo's home isn't writable
and no root is specified it installs into `target/rad-top-install/bin` instead.
For an isolated install test, see [AGENTS.md](AGENTS.md).
