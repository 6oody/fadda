# Build and release (Fadda)

Order matters: `crates/fadda-server/build.rs` embeds `artifacts/fadda/dist/public` into the binary at compile time, so the UI must be built **before** the Windows exe.

```bash
# 1. web UI bundle (embedded into the Rust server)
pnpm --filter @workspace/fadda run build

# 2. Windows exe (mingw cross compiler lives in /tmp/wbin from zig cc)
cd windows-fadda && PATH=/tmp/wbin:$PATH ~/.cargo/bin/cargo build --release --target x86_64-pc-windows-gnu --bin fadda
```

Checks that actually collect tests (plain `cargo test --workspace` reports only doc-tests, so it looks like zero tests ran):

```bash
cd windows-fadda && ~/.cargo/bin/cargo test --workspace --no-fail-fast --lib --bins --tests
```

That is 13 suites, 43 tests, 0 failures. Suites: fadda-cli units, fadda-engine (mft/types/crypto), fadda-guard, fadda-ai/g7, fadda-mover, fadda-server (`tests/api_http.rs`).

Serving and download parity:

```bash
cd windows-fadda && ./target/debug/fadda --serve 17899
curl -s localhost:17899/api/windows-build   # sizeBytes + sha256 of target/x86_64-pc-windows-gnu/release/fadda.exe
```

If you touch the UI after building the exe, rebuild the exe or it ships the old bundle. `windows-fadda/dist/fadda.exe` is a stale copy kept only as a fallback; both servers prefer the release build (pinned by `release_build_is_preferred_over_dist_copy`).
