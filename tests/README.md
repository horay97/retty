# Local tests and benchmarks

Run every command from `tests/`. Install missing tools and fixtures from
[Setup](#setup).

## Tests

```sh
cargo test --release                           # full headless suite
cargo test --release -- --list                 # list test names
cargo test --release -- --ignored --list       # list skipped cases
cargo test --release -- session::              # one area or test, by name
cargo test --release -- --exact vt::utf8/invalid/illegal-lead-80
cargo llvm-cov --release --test suite --html   # coverage report
```

Cases that need a missing shell, font or GPU are skipped. Render tests draw off
screen, so they check neither native windows nor presentation.

### Leaks

```sh
cargo test --release --test leaks                 # terminal, images, sessions, GPU grids
LEAKS_TRACE=1 cargo test --release --test leaks -- graphics::sixel-reset
```

Each case runs a cycle `n` times to warm up, then `n` more, and fails if the
Rust heap grew over the second run. It is its own binary, as its counting
allocator must see one case at a time. `LEAKS_TRACE` prints the heap after each
cycle. Native memory and the real window are checked by `appbench leaks`.

### Conformance

The pinned [esctest2](https://github.com/ThomasDickey/esctest2) suite, run with
Python 3 through a real pseudo-terminal.

```sh
cargo test --release --test conformance
cargo test --release --test conformance -- '^CUPTests\.'   # one class, by regex
```

It fails on failed, incomplete or empty runs. Results, logs and failed inputs go
to `target/conformance/<UTC time>/`. Some cases fail today, so a passing subset
does not establish xterm compatibility.

## Fuzzing

Needs nightly Rust and `cargo-fuzz`. If Homebrew's Cargo rejects `+nightly`, run
`export PATH="$(brew --prefix rustup)/bin:$PATH"` first.

```sh
cargo +nightly fuzz list                                         # targets
cargo +nightly fuzz check                                        # build check
cargo +nightly fuzz run parser -- -dict=fuzz/vt.dict -max_total_time=60
```

Run any target the same way, with its dictionary:

| Target | Dictionary | Checks |
| --- | --- | --- |
| `parser` | `vt.dict` | VT and UTF-8 events across input boundaries |
| `terminal` | `vt.dict` | Fragmented streams, replies, attributes, both screens, resize, restore |
| `terminal_actions` | `vt.dict` | History, viewport, selection, prompts, search, restore |
| `frame` | `vt.dict` | Incremental frames and dirty rows against fresh ones |
| `graphics` | `vt.dict` | Sixel, Kitty and iTerm image commands |
| `clipboard` | `clipboard.dict` | OSC 52 and Kitty transfers and permissions |
| `config` | `config.dict` | Settings, profiles, color schemes and saved sessions |
| `keys` | `keys.dict` | Shortcut round trips and the prefix key |
| `selection` | none | Word, line, link, output and rectangular ranges, reflow |
| `snapshot` | none | Mutated saved screens and restore |
| `layout` | none | Tabs, splits, focus, dragging, undo and saved layouts |
| `input` | none | Keyboard, mouse and paste encoding |
| `status` | none | Status and tab bars fill their width |
| `gesture` | none | Clicks, drags, deep presses and autoscroll |
| `graphics_actions` | none | Image placement, deletion, resizing and decoding |

Seed `config` before its first run:

```sh
mkdir -p fuzz/corpus/config && cp fuzz/seeds/config/* fuzz/corpus/config/
```

A crash is saved under `fuzz/artifacts/<target>/`. Replay it and add a
regression test before fixing it, then move it to `fuzz/regressions/<target>/`.

```sh
cargo +nightly fuzz run parser fuzz/artifacts/parser/crash-…    # replay one crash
cargo +nightly fuzz tmin parser fuzz/artifacts/parser/crash-…   # minimize it
cargo +nightly fuzz cmin parser                                 # minimize the corpus
cargo +nightly fuzz coverage parser                             # corpus coverage
for dir in fuzz/regressions/*/; do                              # replay all regressions
    cargo +nightly fuzz run "$(basename "$dir")" "$dir"* || break
done
```

## Benchmarks

```sh
cargo bench --benches                  # all Criterion benchmarks
cargo bench --benches -- --list        # list cases
cargo bench --bench engine             # parse, term, reflow, search, snapshot
cargo bench --bench session            # PTY session and raw reader
cargo bench --bench input              # key, mouse, paste
cargo bench --bench render             # frame, status, glyphs, GPU if available
cargo bench --bench engine -- parse/   # one group
```

Compare a change against a saved baseline, with any bench in place of `engine`:

```sh
cargo bench --bench engine -- --save-baseline before
# make the change
cargo bench --bench engine -- --baseline before
```

### App benchmarks (macOS)

These open real windows: use an idle machine and leave them focused. A nonzero
exit invalidates the run's timings.

```sh
cargo build --release --bins

target/release/appbench output cursor        # throughput; or ascii, sgr, unicode, osc8, osc133, tui, a file
target/release/appbench latency 40           # key to PTY and key to frame, p50/p95
target/release/appbench loaded-latency 40 2  # latency beside 2, 4 or 8 busy panes
target/release/appbench multi-output 4       # 2, 4 or 8 panes writing at once
target/release/appbench startup              # launch to first prompt
target/release/appbench profiles             # every built-in profile, or one by name
target/release/appbench background           # idle CPU, hidden and visible writers
target/release/appbench lifecycle            # child exit and memory change
target/release/appbench leaks                # memory kept by tabs, splits, settings, images
```

`leaks` repeats each cycle after a warm-up and fails when the whole malloc heap
keeps more than 128 KiB per cycle of 10 tabs, or 64 KiB per cycle otherwise.
The footprint is reported, not checked, since freed pages linger in it. To
find what is kept, record heap graphs and diff them:

```sh
mkdir -p target/memgraph
MallocStackLogging=1 APPBENCH_LEAKS=tabs APPBENCH_MEMGRAPH=target/memgraph target/release/appbench leaks
heap -s --diffFrom=target/memgraph/tabs-warm.memgraph target/memgraph/tabs-after.memgraph
malloc_history target/memgraph/tabs-after.memgraph -fullStacks <address>
```

Behaviour checks, each run the same way:

```sh
for name in split tabs close close-confirm restore resize split-resize zoom \
            scroll search selection visual paste paste-confirm graphics bell progress \
            pointer ime wheel deep-press hide-pointer
do
    target/release/appbench "$name" || break
done
```

`deep-press` opens the system Look Up panel when force click is on, which can
steal focus and fail the run.

Screenshots and comparisons:

```sh
target/release/appbench idle Boring 30 'echo hello && sleep 60'
target/release/appbench snapshot Boring target/a.png 'echo hello'
target/release/appbench snapshot Boring target/b.png 'echo hello' type:hi expect:hi
target/release/appbench compare target/a.png target/b.png target/diff.png
```

`snapshot` takes steps after the script: `move:X,Y`, `cell:X,Y`, `press`,
`release`, `rpress`, `rrelease`, `type:TEXT`, `expect:TEXT`, `selected:TEXT`,
`wait:MS`, or an action name. `compare` fails on any pixel off by more than 16
per channel; set `APPBENCH_MAX_DIFF_PERCENT` to allow some.

Profile with Instruments:

```sh
mkdir -p target/traces
xcrun xctrace record --template "Time Profiler" --output target/traces/output.trace --launch -- target/release/appbench output cursor
xcrun xctrace record --template "Metal System Trace" --output target/traces/idle.trace --attach appbench --time-limit 10s
```

## Cleaning

`cargo clean` here leaves the parent build and `fuzz/` alone. Add `--dry-run`
to preview.

| Remove | Command |
| --- | --- |
| Debug builds | `cargo clean --profile dev` |
| Release builds, benches and tools | `cargo clean --release` |
| Fuzz builds | `cargo clean --manifest-path fuzz/Cargo.toml` |
| Criterion reports and baselines | `rm -rf target/criterion` |
| Conformance results | `rm -rf target/conformance` |
| Generated workloads | `rm -rf target/workloads-v1` |
| Leftover appbench homes | `rm -rf target/appbench-*` |
| Instruments traces | `rm -rf target/traces` |
| Heap graphs | `rm -rf target/memgraph` |
| Snapshots | `rm -f target/*.png` |
| Suite coverage | `rm -rf target/llvm-cov-target target/llvm-cov` |
| Fuzz coverage | `rm -rf fuzz/coverage target/fuzz-coverage` |
| Fuzz corpora | `rm -rf fuzz/corpus` |
| Fuzz crashes (keep until each has a test) | `rm -rf fuzz/artifacts` |
| **All of `target/`** | `cargo clean` |

## Setup

```sh
cargo install cargo-llvm-cov cargo-fuzz
rustup component add llvm-tools-preview
rustup toolchain install nightly --component llvm-tools-preview
```

Font tests use `tests/fonts/` and `../assets/fonts/`.

<details>
<summary>Unicode 17.0.0 data, for the <code>screen::text</code> tests</summary>

```sh
mkdir -p third_party/unicode-17.0.0
for f in auxiliary/GraphemeBreakTest.txt EastAsianWidth.txt emoji/emoji-data.txt extracted/DerivedGeneralCategory.txt; do
  curl -fsSL "https://www.unicode.org/Public/17.0.0/ucd/$f" -o "third_party/unicode-17.0.0/${f##*/}"
done
shasum -a 256 third_party/unicode-17.0.0/*
```

| File | SHA-256 |
| --- | --- |
| `DerivedGeneralCategory.txt` | `d62e5bab70ca74f099343f71224fa051cb1fdd61a1ab45c0488c44cfc0b6102e` |
| `EastAsianWidth.txt` | `ea7ce50f3444a050333448dffef1cadd9325af55cbb764b4a2280faf52170a33` |
| `GraphemeBreakTest.txt` | `e2d134d2c52919bace503ebb6a551c1855fe1a1faec18478c78fff254a1793ec` |
| `emoji-data.txt` | `2cb2bb9455cda83e8481541ecf5b6dfda66a3bb89efa3fa7c5297eccf607b72b` |

</details>

<details>
<summary>Pinned esctest2, for conformance</summary>

```sh
rev=2798f12149a19c3295e9b4853ab2da4b2eff1b2b
mkdir -p third_party
curl -fsSL "https://codeload.github.com/ThomasDickey/esctest2/tar.gz/$rev" -o third_party/esctest.tar.gz
echo '04b01a8343045a6801ea9a2a849b339e1b41179197102363a43fab13b25a2e1e  third_party/esctest.tar.gz' | shasum -a 256 -c - &&
  tar -xzf third_party/esctest.tar.gz -C third_party
```

</details>
