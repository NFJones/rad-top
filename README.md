# rad-top

**rad-top** is a read-only terminal dashboard for Radiance inference servers.
When requests queue up, you can see which GPU has the least free memory
and how much each model uses, even when parked. rad-top polls the Radiance
API once a second without direct access to Docker, GPUs, or the server’s
filesystem.

## Install from source

On Linux or macOS, install stable Rust with Cargo, a C compiler, CMake, and
`just`. From the repository root, run:

```sh
just install
```

Make sure the install directory is on your `PATH`. It’s usually `~/.cargo/bin`.
If Cargo’s home isn’t writable and `CARGO_INSTALL_ROOT` is unset, `just install`
uses `target/rad-top-install/bin` instead.

**Try it without a server or API key:** run `rad-top --demo` after installation
or `just demo` from the repository without installing. Press `q` to quit.

## Connect to Radiance

Run `rad-top` for the live dashboard or `rad-top --once` for a plain-text
snapshot. Both use `http://127.0.0.1:8000` by default and target the
Radiance 2.12.1 dashboard API.

For a remote server, use its HTTPS base URL without `/v1`. If it requires
authentication, pass the path to a private file (mode `0600`) containing
your Radiance API key. Never put the key itself on the command line.

```sh
rad-top --url https://radiance.example.org --key-file /path/to/private.key
```

The key file takes precedence over `RADIANCE_API_KEY`. If neither is set,
rad-top looks for a saved key **only for the default local URL**. Without
a key, it tries anonymous access.

**Optional:** `rad-top --save-key` prompts for an existing local API key and
stores it in **plaintext** in a private file. `rad-top --forget-key` removes
the local copy without revoking the key.

## Use the dashboard

Start with an **80×24** terminal or use **120×32** for full diagnostics.
The dashboard follows active work by default. `>` marks the selected model.

| Key | Action |
| --- | --- |
| `↑` / `↓` or `k` / `j` | Select a model |
| `a` | Resume following active work |
| `d` | Toggle diagnostics |
| `Space` / `r` | Pause or resume sampling / refresh once |
| `?` / `q` | Show help / quit |

`ACTIVE` counts requests in progress and includes the limit when reported
(`1/4` means one active request out of four allowed). `WAIT` counts queued
requests. `TOK/S` shows how many tokens the model generates per second.
A dash means unavailable, not zero. `STALE` means the data is no longer live.

See `rad-top --help` for options and [SPEC.md](SPEC.md) for metric definitions.
