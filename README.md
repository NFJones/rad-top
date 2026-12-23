# rad-top

**rad-top is a read-only terminal dashboard for Radiance inference servers.**
See which models are loaded, which GPU has the least free memory, and whether
requests are waiting. rad-top polls the Radiance dashboard API once a second
without needing access to Docker, the GPUs, or the server’s filesystem.

## Install from source

On Linux or macOS, install current stable Rust with Cargo, a C compiler,
CMake, and `just`. From the repository root, run:

```sh
just install
```

Make sure the install directory is on your `PATH`. It’s usually `~/.cargo/bin`.
If Cargo’s home isn’t writable and `CARGO_INSTALL_ROOT` is unset, `just install`
uses `target/rad-top-install/bin` in the repository instead.

## Try the demo

```sh
rad-top --demo
```

The demo uses synthetic data and needs no server or API key. Press `q` to quit.
To try it before installing, run `just demo` from the repository root.

## Connect to Radiance

Run `rad-top` to monitor `http://127.0.0.1:8000` by default. For a remote
server, use HTTPS and pass the server root, not `/v1`:

```sh
rad-top --url https://radiance.example.org --key-file /path/to/private.key
```

Pass the path to a private file containing your Radiance API key (mode `0600`),
never the key itself. `--key-file` (or `RAD_TOP_KEY_FILE`) takes precedence
over `RADIANCE_API_KEY`. If neither is set, rad-top checks for a saved key
**only at the default local URL**. Without a key, it tries anonymous access.

**Optional local setup:** `rad-top --save-key` prompts for an existing key
and stores it in **plaintext** in a private file (`0600`). It prints the file
path. `rad-top --forget-key` deletes the local copy without revoking the key.

## Use the dashboard

The model table shows requests, decode speed, and memory use together.
In this example, `qwen4` is parked but still holds 3 GiB on each GPU while
one request waits:

```text
   MODEL                 STATE         ACTIVE  WAIT   TOK/S   GPU0   GPU1   HOST
 > mistral-nano          decode           1/4     0   134.0   25.3   25.3   48.0
   qwen4                 parked             0     1       -    3.0    3.0   20.0
```

Use **80×24** for the overview or **120×32** for full diagnostics.
A dash means unavailable, not zero. `STALE` means the last snapshot is
still visible but no longer live.

- `j` / `k` or ↓ / ↑: select a model. Press `a` to follow active work again.
- `d`: toggle diagnostics. `Space`: pause or resume. `r`: refresh once.
- `?`: show all controls. `q`: quit.

Run `rad-top --once` for a plain-text snapshot or `rad-top --help` for all
options. See [SPEC.md](SPEC.md) for metric definitions and API details.
