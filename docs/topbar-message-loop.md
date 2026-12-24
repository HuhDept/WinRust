# topbar: input priority over paint (mouse stutter fix)

## Symptom

Hovering/clicking over the bar and flyouts (notably Quick Settings) stuttered:
the pointer appeared to freeze for a frame, then jump. Temporary
`WINRUST_PERF=1` instrumentation (`%TEMP%\topbar-perf.log`) showed, over
thousands of messages:

```
WM_PAINT   queued_age=15-16ms  handler=13-19ms
WM_TIMER   queued_age=0-16ms   handler=0.0-0.2ms
```

`queued_age` is `MSG.time` age at dispatch; `handler` is dispatch time.
Every paint waited one full 60 Hz interval and then ran for almost the
whole next interval, while timers were nearly free. The bottleneck was
paint cost, but the *stutter* was scheduling: with a strict FIFO loop, any
`WM_MOUSEMOVE`/click posted during a ~15 ms paint waited behind it.

## Root cause (vs. `main`)

On `main` (`e92668f`), both the main loop and the `--preview` loop in
`plugins/topbar/src/startup.rs` were:

```rust
while winrust_common::msg::next(&mut m) { // GetMessageW, strict FIFO
    if fly::start_admin_key(&m) { continue; }
    TranslateMessage(&m);
    DispatchMessageW(&m);
}
```

All windows share this one thread (Windows delivers messages to the
thread that owns the window, so this cannot be split by moving windows).
A full-window `WM_PAINT` (glass bake in `liquid::surface::base`, layout,
icon lookup, D2D text) therefore delayed all input posted during it.

## Fix 1: priority message loop (`startup.rs`)

`run_priority_loop()` now replaces both `GetMessageW` loops:

1. **Drain queued input first** with `PeekMessageW(PM_REMOVE)`, restricted
   to keyboard (`WM_KEYFIRST..=WM_KEYLAST`), mouse
   (`WM_MOUSEFIRST..=WM_MOUSELAST`) and `WM_INPUT`. Clicks/keys dispatch
   immediately; `WM_MOUSEMOVE` bursts coalesce to the latest position per
   drain (hover only ever reads the latest x/y) and are delivered before
   the next paint.
2. **Then take the next message with blocking `GetMessageW`** — paint,
   timers and shell messages. A pending paint is serviced only once no
   input is waiting, and input posted while a paint runs is picked up on
   the next drain, before the following paint.

> Do not "simplify" this back to `PeekMessageW` for `WM_PAINT`. Paints
> and timers are *generated*, not queued, and `PeekMessageW(PM_REMOVE)`
> does not remove a `WM_PAINT` — it clears only when `BeginPaint` runs.
> Holding a peeked paint in a pending list re-peeks the same message
> forever: 100% CPU and no paint ever dispatched. That regression was
> introduced and fixed during this change; `GetMessageW` is the correct
> primitive for generated messages, `PeekMessageW` only for queued input.

## Fix 2: one deferred D2D text pass per flyout (`fly/draw.rs`)

Only Calendar wrapped its paint in
`dwrite::begin_text_frame`/`finish_text_frame`; every other flyout kind
paid a full Direct2D `BindDC`/`BeginDraw`/`EndDraw` cycle per label
(~70 ms per Quick hover repaint in the earlier profile). `paint()` now
opens one text frame before the per-kind painter and finishes it after,
for all kinds.

## Perf instrumentation: added, then removed

`plugins/topbar/src/perf.rs` (dispatch/paint/hover timers behind
`WINRUST_PERF=1`) was temporary diagnostic tooling only. It was removed
entirely once the cause was confirmed — no `perf` module, no
`WINRUST_PERF` reads, no `%TEMP%\topbar-perf.log` writes remain — so
this change is net-neutral against `main` on that axis. Do not re-add
per-message file logging to the UI thread; it serializes disk I/O into
the handler path it is measuring.

## Comparison with `main`

| Area | `main` (`e92668f`) | This change |
|---|---|---|
| Message loop | FIFO `GetMessageW` (`winrust_common::msg::next`) in main + preview loops | `run_priority_loop`: queued-input `PeekMessageW` drain, then blocking `GetMessageW` |
| `WM_MOUSEMOVE` | dispatched in queue order | coalesced to latest per drain, delivered before paint |
| Flyout text | D2D frame per label, except Calendar | one deferred D2D frame per paint, all kinds |
| Perf logging | none | none (temporary, fully reverted) |

`git diff main --stat`: `plugins/topbar/src/startup.rs`,
`plugins/topbar/src/fly/draw.rs` only.

## Verification

- `cargo check -p topbar -p winrust-common` — clean.
- `cargo build -p topbar --release` — clean.
- `cargo test -p winrust-common --lib` — 202 passed.
- Manual: redeploy with `deploy-topbar.ps1`; idle CPU back to ~0, bar
  paints, hover/click no longer hitch behind paints.

## Known limit

Paint cost itself (~13-19 ms with glass on) is unchanged by Fix 1 — the
loop only guarantees input is not queued behind it. Reducing paint time
further (e.g. skipping the `liquid::surface::base` glass bake when its
key is unchanged) is a separate, rendering-risky change.
