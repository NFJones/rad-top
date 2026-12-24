<div align="center">
  <h1>rad-top</h1>
  <p>
    <a href="https://github.com/NFJones/rad-top/stargazers"><img alt="GitHub stars" src="https://img.shields.io/github/stars/NFJones/rad-top?style=flat-square"></a>
    <a href="https://github.com/NFJones/rad-top/forks"><img alt="GitHub forks" src="https://img.shields.io/github/forks/NFJones/rad-top?style=flat-square"></a>
    <a href="https://github.com/NFJones/rad-top/issues"><img alt="GitHub issues" src="https://img.shields.io/github/issues/NFJones/rad-top?style=flat-square"></a>
    <a href="https://crates.io/crates/rad-top"><img alt="crates.io version" src="https://img.shields.io/crates/v/rad-top?style=flat-square"></a>
    <a href="https://github.com/NFJones/rad-top/blob/main/LICENSE"><img alt="MIT license" src="https://img.shields.io/github/license/NFJones/rad-top?style=flat-square"></a>
  </p>
  <div align="center">
  <picture>
      <img
        src="./resources/image.png"
        width="800"
        alt="rad-top demo"
      />
  </picture>
</div>

***

**rad-top** is a read-only terminal dashboard for Radiance inference servers.
When requests queue up, you can see which GPU has the least free memory
and how much each model uses, even when parked.

## Install

On Linux or macOS, use current stable Rust with Cargo, a C compiler, and CMake.
To install a published release from crates.io:

```sh
cargo install rad-top --locked
```

To build from a checkout instead, install `just` and run from the repository root:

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

See `rad-top --help` for options and the [specification](https://github.com/NFJones/rad-top/blob/main/SPEC.md) for metric definitions.

## License

Licensed under the [MIT License](https://github.com/NFJones/rad-top/blob/main/LICENSE).
