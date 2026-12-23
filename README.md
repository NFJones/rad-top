# rad-top

**rad-top** is a read-only terminal dashboard for Radiance inference servers.
See which models are loaded, how much GPU memory each holds, and how many
requests are waiting. rad-top polls the dashboard API once a second without
direct access to Docker, the GPUs, or the server’s filesystem.

## Install from source

On Linux or macOS, install stable Rust with Cargo, a C compiler, CMake, and
`just`. From the repository root:

- `just demo` runs a synthetic workload without a server or key. Press `q` to quit.
- `just install` installs `rad-top`, usually in `~/.cargo/bin`.

Add the install directory to your `PATH` if needed. If Cargo’s home isn’t
writable and `CARGO_INSTALL_ROOT` is unset, the fallback is `target/rad-top-install/bin`.

## Connect to Radiance

Run `rad-top` for the live dashboard (default: `http://127.0.0.1:8000`),
`rad-top --once` for a plain-text snapshot, or `rad-top --demo` for the demo.

For a remote server, use the HTTPS server root, not `/v1`. If authentication
is required, pass a private file (mode `0600`) containing your Radiance API key:

```sh
rad-top --url https://radiance.example.org --key-file /path/to/private.key
```

Never put the key itself on the command line. rad-top checks `--key-file`
(or `RAD_TOP_KEY_FILE`), then `RADIANCE_API_KEY`, then a saved key (default
local URL only). Without a key, it tries anonymous access.

**Optional:** `rad-top --save-key` prompts for a local server key and saves it
in **plaintext** in a private file. `rad-top --forget-key` removes that copy
without revoking the key.

## Use the dashboard

Use **80×24** for the overview or **120×32** for full diagnostics. The
dashboard follows active work by default. `>` marks the selected model.

```text
   MODEL                 STATE         ACTIVE  WAIT   TOK/S   GPU0   GPU1   HOST
 > mistral-nano          decode           1/4     0   134.0   25.3   25.3   48.0
   qwen4                 parked             0     1       -    3.0    3.0   20.0
```

Here, `mistral-nano` has one active request out of a limit of four and is
generating 134 tokens per second. `qwen4` is parked but still holds 3 GiB on
each GPU, with one request waiting. A dash means unavailable, not zero.
`STALE` means the snapshot is no longer live.

- `j` / `k` or ↓ / ↑: select a model. Press `a` to follow active work again.
- `d`: toggle diagnostics. `Space`: pause or resume. `r`: refresh once.
- `?`: show all controls. `q`: quit.

See `rad-top --help` for options and [SPEC.md](SPEC.md) for metric definitions.
