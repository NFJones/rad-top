# rad-top

**rad-top** is a read-only terminal dashboard for Radiance inference servers.
When requests queue up, you can see which GPU has the least free memory
and how much each model uses, even when parked. rad-top polls the Radiance
API once a second without direct access to Docker, GPUs, or the server’s
filesystem.

## Install from source

On Linux or macOS, you’ll need stable Rust with Cargo, a C compiler, CMake,
and `just`. Run these commands from the repository root:

```sh
just install
rad-top --demo
```

The demo needs no server or API key. Press `q` to quit. To try it without
installing, run `just demo` instead.

If `rad-top` isn’t found, add the install directory to your `PATH`. It’s
usually `~/.cargo/bin`. If Cargo’s home isn’t writable and `CARGO_INSTALL_ROOT`
is unset, `just install` uses `target/rad-top-install/bin` instead.

## Connect to Radiance

Run `rad-top` for the live dashboard or `rad-top --once` for a plain-text
snapshot. Both default to `http://127.0.0.1:8000` and target the Radiance
2.12.1 dashboard API.

For a remote server, use its HTTPS base URL without `/v1`. If authentication
is required, pass the path to a file containing your Radiance API key (mode
`0600`), never the key itself:

```sh
rad-top --url https://radiance.example.org --key-file /path/to/private.key
```

rad-top checks `--key-file` (or `RAD_TOP_KEY_FILE`), then `RADIANCE_API_KEY`,
then a saved key **only for the default local URL**. Without credentials,
it tries anonymous access.

**Optional:** `rad-top --save-key` prompts for an existing local API key and
stores it in **plaintext** in a private file. `rad-top --forget-key` removes
the local copy without revoking the key.

## Use the dashboard

The overview fits **80×24**. Use **120×32** for full diagnostics.
The dashboard follows active work by default. `>` marks the selected model.

- `j` / `k` or ↓ / ↑: select a model. Press `a` to follow active work again.
- `d`: toggle diagnostics. `Space`: pause or resume. `r`: refresh once.
- `?`: show all controls. `q`: quit.

In the model table, `ACTIVE` shows requests against the reported limit
(e.g. `1/4`), `WAIT` counts queued requests, and `TOK/S` shows decode speed.
A dash means unavailable, not zero. `STALE` means the data is no longer live.

See `rad-top --help` for options and [SPEC.md](SPEC.md) for metric definitions.
