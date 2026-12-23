# rad-top behavior contract

## Transport

Target: the Radiance 2.12.1 dashboard protocol. Issue only GETs. Append paths to
the configured base, preserving any reverse-proxy path prefix. Do not follow
redirects or use implicit HTTP proxies. Reject URL credentials, queries, fragments
and non-HTTPS URLs except HTTP on localhost or loopback. Read a bearer key at
startup from an explicit private regular file, then `RADIANCE_API_KEY`, then
the current user's saved key for `http://127.0.0.1:8000/` only. Without a key try an
anonymous read. Never print response bodies, keys, request IDs, paths from the
server, session names, or prompt text. Demo mode does not connect or read a key.

On Unix, `--save-key` prompts without echo and atomically replaces the plaintext
`radiance.key` in the user's private `rad-top` configuration directory (absolute
`XDG_CONFIG_HOME`, otherwise `$HOME/.config`). The directory must be owned by
the user, mode 0700; the saved regular file must be private and user-owned.
`--forget-key` removes only that file. Both commands exit without network access.

1. Read `history` immediately and on a one-second schedule. `live` holds the
   fleet; `t` contains Unix seconds and `c` holds aligned nullable columns.
   Use the latest timestamp as the next `since` cursor. Skip missed ticks; no
   concurrent polling rounds. Manual refresh resets the schedule.
2. Discover `pool` and `routes_to` via `v1/models` on initial load, manual
   refresh, fleet membership/state change, or recovery from a transient error.
   This is the last advertised route, not a promise about the next request.
3. Request `history?model=...&since=...` for resident physical models only, at
   most four concurrently. The initial detail window is the last minute relative
   to the fleet cursor. Overlap one millisecond on subsequent reads and bound
   recovery to the visible window. Deduplicate samples by timestamp and finished
   requests by ID plus `at` (Unix milliseconds). Do not render request IDs.
4. A request has a 1.8 s deadline and a 16 MiB response limit. The round has a
   5 s deadline. Pausing prevents new scheduled reads; an in-progress round may
   complete. Stop automatic retries of a refused scope (401/403) until manual
   retry or reinitialization. Transient errors retry on the regular cadence.

## Display semantics

- Fleet health precedence: authorization required, connecting/offline without a
  snapshot, stale after a fleet error or three seconds without a new sample,
  degraded on model failure or partial telemetry errors, waiting, busy, idle.
  Paused is independent of freshness. Display age uses a local monotonic clock.
  A change of server version or decrease in uptime resets state. Model reloads
  and counter resets discard incompatible history. A model leaving residency
  loses its detailed history, not its fleet row.
- Exclude adapters, children and discovered virtual pool IDs from physical
  counts. Account explicit `vram_bytes_by_card` even for parked or loading
  models. Fall back to `vram_bytes_per_card` only on a resident model's listed
  cards. Physical used = total − free. Named allocations are subtracted first,
  queues are limited to the remainder, then other memory is the residual. An
  inconsistent breakdown is unavailable, never negative. GiB means 2^30 bytes.
- Model host memory includes parked copies plus pinned bytes when reported.
  Fleet host usage is `host.held_bytes` against `host.budget_bytes`, not the
  sum of displayed rows. The overview identifies the least-free GPU across the
  fleet even when it is outside the displayed GPU window. Notices surface the
  most important reported exception; they do not infer a cause from high use.
- Render samples for up to 60 seconds (400 points and 500 recent completions
  per resident model). Sparklines show bucket peaks scaled independently;
  gaps are not zeroes. Prefer `decode` and `prefill` history rates over sticky
  live averages. Acceptance is the sampler's `accept` fraction; prefix hit
  rate is the fraction of prompt tokens reused. TTFT is the median of known
  recent `ttft` seconds. Preemptions are cumulative for that model load.
  Drops sum reported `dropVram`, `dropHost`, `dropRun`, and `dropHit` rates,
  not transfers to host or dead entries. `k` means 1,000 tokens.
- API additions are ignored. Missing optional values show a dash or an absent
  section. Invalid required fields, unsorted times or mismatched column lengths
  fail only their scope. Never use raw terminal control characters from labels.
- The default 80×24 overview reserves a notice line above capacity. Model rows
  show work and holdings together, followed by the pool route and selected
  resident's TTFT, trends and cache metrics. Wide layouts (108+ columns) add
  GPU power, memory utilization and per-model TTFT. `d` toggles
  diagnostics without resetting model selection or GPU position. The full
  diagnostics layout targets 120×32. Selection, severity and missing values do
  not depend on color. `--theme` accepts `terminal`, `dark`, and `light`;
  `--no-color` and `NO_COLOR` override them.
- Interactive mode requires terminal stdin and stdout. `--once` renders the
  detailed view in plain text and exits nonzero on a fleet or configuration
  failure. Partial failure is shown in the snapshot. No samples persist to disk.
