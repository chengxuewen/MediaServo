# SDK delivery tree layout

> One unified tree per version, built by the `sdk` target of `mediaservo.sh`.
> This page documents the **implemented** surface; the `web` leg (S2) is pending
> on the `web-stat-latency` B9 work, and the FFmpeg closure (S0.5) is pending.

## Tree

The delivery root is one versioned directory:

```
<SDK_ROOT>                       SDK_ROOT = $MEDIASERVO_SDK_ROOT (default <out>/sdk/<version>)
├── include/                     C (.h) and C++ (.hpp + detail/) headers, one root
├── lib/                         libmediaservo_*.so* + pkgconfig/ + cmake/mediaservo/
├── bin/                         framebus tools (stats/top) + viewer
├── python/                      lib/python3.X/site-packages + wheel/
├── node/                        mediaservo/ (mediaservo.node, package.json, lib/index.mjs)
├── docs/                        sdk-cxx reference volumes
├── examples/                    C/C++ SDK examples
├── licenses/                    third-party licenses
├── manifest.d/<leg>.json        per-leg shard (version, commit, dirty, generated_at)
├── MANIFEST.json                finalize output (all legs + complete flag)
└── SHA256SUMS                   finalize output (checksums of every file)
```

There is **one** `include/` (no `c/` / `cxx/` split). `package --only` takes the
**same leg vocabulary** as build/deploy (`native`/`python`/`node`/`web`); `c` and
`cxx` are one-cycle deprecated aliases of `native` (both always shipped the
identical native tarball).

## Legs

| Leg | Meaning | Status |
|-----|---------|--------|
| `native` | C/C++ cdylibs + headers + pkgconfig/cmake + tools + examples + docs | ✅ |
| `python` | wheel + `pip --prefix` site-packages under `python/` | ✅ |
| `node` | napi `mediaservo.node` package under `node/` | ✅ (runtime load needs the S0.5 FFmpeg closure) |
| `web` | web client tarball under `web/` (pure JS/TS, independent unit) | ⛔ pending S2 (B9) |

`native-all` is accepted as an alias that builds the `native` leg.

## Commands

```
build sdk [--only LEG] [--clean | --clean-all] [--release]
deploy sdk [--only LEG] [--release]              # no --prefix (tree location is fixed)
build:deploy sdk [--only LEG] [--clean | --clean-all]
package sdk [--only LEG] [--dist DIR] [--allow-dirty] [--release]
clean sdk --keep N [--dry-run] | clean sdk --all
```

- `--only LEG` (build/deploy): `native` · `python` · `node` · `web` · `native-all`.
  A repeated `--only` is rejected. It may be given once.
- `--only LEG` (package): `native` · `python` · `node` · `web` — the same vocabulary
  as build/deploy. `c`/`cxx` are deprecated one-cycle aliases of `native`.
- No `--only`: `build sdk` and `deploy sdk` do **all available legs** (currently
  native/python/node). `deploy sdk` (no `--only`) also **finalizes**.
- `build` writes only to `build/staging/sdk/<leg>/`; `deploy` copies staging into
  `<SDK_ROOT>/<version>/`. Missing staging on deploy → error (run build first).
- `--clean` / `--clean-all` are an orchestration pre-step (clears the version tree),
  not forwarded to build/deploy; `deploy sdk --clean` is rejected.
- `deploy sdk --prefix` is rejected — relocating the tree uses `MEDIASERVO_SDK_ROOT`.
- Exit codes: `0` success · `1` state-level (missing shard/staging, incomplete
  release) · `2` bad arguments (unknown/repeated `--only`, `--prefix`, etc.).

## Manifest

Every `deploy sdk --only <leg>` writes `manifest.d/<leg>.json`. A no-`--only`
`deploy sdk` runs **finalize**, merging the shards into `MANIFEST.json` with:

- `complete: true` only when every required leg (**native · python · node**, the
  legs that link the native core) is present, every shard's `source_commit == HEAD`,
  and no shard is dirty;
- otherwise `complete: false`.

`web` is a pure JS/TS client package (`www/packages/*`, consumed over WS/REST, no
native linkage): it is a **separate delivery unit** with its own version, so its
absence never marks the native SDK incomplete. It keeps its own `--only web`
package path.

`package sdk` (no `--only`) requires `complete: true`; `--allow-dirty` packages a
dirty tree into `dist/dirty/`. Partial builds never write `MANIFEST.json`.

## `out/bindings` (independent real tree)

`out/bindings` is a **real tree** installed by `deploy bindings` (cmake install
rows, same `build/presets/bindings` source as the SDK). It is the stable
`-I/-L out/bindings` contract for external consumers.

- `deploy sdk` does **not** touch it — the old "window" of symlinks into
  `out/sdk/<ver>/` is retired (D310 ruling 6/7). sdk and bindings are assembled
  independently, so the bindings lifecycle is decoupled from the versioned SDK
  tree.
- The cmake install carries `STALE_GLOB "libmediaservo_*.so.[0-9]*"`: installing
  a new version deletes older version-suffixed `.so` corpses first, so the tree
  never accumulates mixed versions.
- Keep it in step with the release: run `deploy bindings` alongside `deploy sdk`
  (`package sdk-field`/`sdk-client` warn when the bindings lib version does not
  match the workspace version).

## Package formats

`package sdk --only LEG` produces the ecosystem-native artifact:

| LEG | Artifact |
|------|----------|
| `native` (aliases `c` / `cxx`) | `<brand>-sdk-native-<ver>-<platform>-<arch>.tar.gz` (include/lib/tools/examples/docs/licenses) |

The `native` package carries **all four families** (`field`/`link`/`deck`/`client`)
in one archive, and **one `include/mediaservo/` root holds both the C headers
(`*.h`) and the C++ headers (`*.hpp`)** — so `c`, `cxx`, and `native` all ship the
same bytes; `c`/`cxx` are one-cycle aliases, not separate artifacts.
| `python` | the built `mediaservo-<ver>-py3-none-<platform>.whl` |
| `node` | `<brand>-sdk-node-<ver>-<platform>-<arch>.tgz` |
| `web` | the web tarball (S2) |

All native/node archives carry a versioned top-level directory
`<brand>-<target>-<ver>-<platform>-<arch>/`, so
`tar xzf <pkg> -C <prefix> --strip-components=1` lands the tree directly at
`<prefix>` for every package. `platform`/`arch` are normalized like the CPack
family (`linux`/`darwin`/`win32`, `amd64`/`arm64`); the python wheel keeps pip's
`linux_x86_64` spelling (external convention, not normalized).

## Migration

- `build bindings` / `deploy bindings` / `package bindings` remain as compatibility
  entry points; `bindings` is a one-cycle alias of `sdk-field`. New work uses `sdk`.
- `out/bindings` is a **real tree** filled by `deploy bindings` (not a window of
  `out/sdk`): `deploy sdk` no longer refreshes it, and the `RefreshWindow` symlink
  pass is retired. Legacy consumers still use the stable `-I/-L out/bindings` paths;
  the window **removal condition** is "no external consumer references
  `out/bindings` any more" (see `sdk-delivery` successor plan
  `host-lifecycle-stop-zombies`-adjacent items and the deprecation cycle for
  `build/deploy/package bindings`).
- The published registry step (npm/PyPI) is out of scope here — this tree ships
  offline artifacts + tarballs.
- Wire evolution 0.2.0-rc.1 layout additions: `crates/mediaservo-link/src/catalog.rs` (topic/schema/
  attrs single source), `tests/version_mismatch.rs`, `tests/token_migration.rs`,
  `scripts/check-topic-catalog.sh`, `scripts/e2e-framebus-wire-v1.sh`; C ABI adds
  `MEDIASERVO_LINK_ERR_VERSION_MISMATCH (-10)` and `mediaservo_link_list_topics_info`; C++ `TopicInfo`
  exposes wire/schema/attributes.