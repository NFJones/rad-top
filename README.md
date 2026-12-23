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
`rad-top --once` to print a detailed plain-text snapshot without taking over
the terminal, or `rad-top --demo --once` for a sample. `--ascii` replaces
Unicode graphics. `--theme terminal` (the default) uses your terminal's
palette; `--theme dark` and `--theme light` use paired true-color palettes.
`--no-color` or `NO_COLOR` disables both foreground and background colors.
There is no daemon to install.

## Reading the screen

Example, abbreviated synthetic data:

```text
 rad-top  WAITING  DEMO   sample 0.2s ago
 1 active   1 waiting   1 resident   1 parked   4 cold   0 failed
 ! qwen4 waiting for GPU space
 CAPACITY   GiB / memory held
 Device            Free  Memory          Used / total    Busy    Temp
 GPU 0 (least)      2.3  ###########.   29.6 /   31.9     94%     71C
 GPU 1              2.5  ###########.   29.4 /   31.9     91%     69C
 Host pinned       28.0  #########...   68.0 /   96.0  budget
 MODELS  6 physical  memory in GiB   AUTO: following active work
   MODEL                 STATE         ACTIVE  WAIT   TOK/S   GPU0   GPU1   HOST
 > mistral-nano          decode           1/4     0   134.0   25.3   25.3   48.0
   qwen4                 parked             0     1       -    3.0    3.0   20.0
 Pool background -> mistral-nano
 > mistral-nano   60s / separate scales   TTFT p50 0.80s
 Decode     134.0 tok/s   ##@@@..#@@@##@@@@##@.@
 Prefill      0.0 tok/s   .@.......@...@...@....
 KV 340.0k / 907.1k tokens    Prefix 98%    Draft 64%
 d details   j/k select   a auto   Space pause   ? help   q quit   h/l GPUs
```

Start with the overview at **80×24** or larger. Press `d` for diagnostics;
**120×32** fits the full breakdown. The model list scrolls with selection and
follows active work by default.

Blue/cyan links memory bars and holdings. Green highlights active work and
decode rates, violet marks selection, routing and keys, amber flags waits or
degraded data, and red marks failures. `>` identifies the selected model even
in monochrome. Use `--theme light` or `--theme dark` for a matched background.

| Key | Action |
| --- | --- |
| `↑` / `↓` or `k` / `j` | Select a model and keep its summary in view. This never pins a model on the server. |
| `a` | Follow active work again. |
| `d` / `Esc` | Toggle overview and diagnostics / return to the overview. |
| `←` / `→` or `h` / `l` | Move the two-card window on larger systems. |
| `p` | Open diagnostics and cycle virtual routing pools. |
| `Space` | Pause or resume automatic sampling. |
| `r` | Refresh once, including while paused, or retry a refused scope. |
| `?` / `Esc` | Toggle / close help. |
| `q` / `Ctrl-C` | Quit and restore the terminal. |

- **Capacity** flags the GPU with the least reported free VRAM, even if it is
  outside the current two-card window. The bar shows used VRAM as a share of
  that GPU's total. Busy is utilization, not allocation or a health warning.
  Host pinned is Radiance's pinned-memory budget, **not** system RAM. The
  monitor does not predict whether an unloaded model will fit.
- **Models** show state, active requests against the reported cap, waits,
  decode tokens/s and GPU/host holdings. A parked model may still hold memory.
  Wide screens add median time to first token (TTFT) per model, GPU power
  and memory utilization.
- **Below the table**, see the current pool route and the selected model's
  TTFT, cache metrics and 60-second trends. Decode and prefill have independent
  scales: compare the numbers, not the heights, across charts.
- **Diagnostics** add GPU allocation breakdowns, expert tiers and lifecycle
  counters in the full view. KV is part of
  an allocation, not extra VRAM. Expert tier counts are units, not bytes.
  See [SPEC.md](SPEC.md).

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
