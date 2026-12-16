# SDK selection & cross-family contracts

> One page to answer "which SDK do I use?" and "what do all of them guarantee?".
> The per-family volumes live in `sdk-cxx/` (`field.md`, `client.md`, `link.md`, `deck.md`);
> this page does not repeat their API tables, only the choices and the shared rules.
> The delivery tree layout and `sdk` commands live in [`sdk-layout.md`](sdk-layout.md).

## 1. Pick a family

| Family | What it does | Languages | Transport | Lifecycle | Start here |
|---|---|---|---|---|---|
| **`field`** | Device-side **push**: capture or built-in frame source → WebRTC → server | C · C++ · Python | WS signaling + WebRTC | `mediaservo_field_push_connect` → publish → `close` / `PushSession` | `sdk-cxx/field.md` |
| **`client`** | Cockpit/consumer side: signaling, room join, consume video, control channel | C · C++ (Python/Node: planned, see §2) | WS signaling + WebRTC | `session_create` → consume → `close` / `Session`+`Consumer` | `sdk-cxx/client.md` |
| **`link`** | On-device IPC: shared-memory **frame bus** + a signaling session | C · C++ · Python | iceoryx2 SHM (+ WS for signaling) | `bus_attach` → `subscribe`/`publish` → `close` / `Bus`+`Stream` | `sdk-cxx/link.md` |
| **`deck`** | Local capture, record and playback (FFmpeg embedded) | C · C++ · Python | local files + FrameBus | `open` → start/record/play → `close` / `CameraSource`+`Recorder`+`Player` | `sdk-cxx/deck.md` |

> **Web (browser/frontend)**: independent JS/TS client packages (e.g. `www/packages/client`), using WS/REST, **not linked against the native core**; not part of SDK `complete` (PIT-279; `complete`=native/python/node). See [`sdk-layout.md`](sdk-layout.md) for the tree layout.

Decision rules, in order:

1. **Media crossing a network boundary to or from a server** → `field` (send) or `client` (receive).
2. **Two processes on the same machine sharing frames or signaling** → `link` (it does not talk to the server itself).
3. **Read/write local media files** → `deck`.
4. **Not sure between `field` and `link`**: `link` is IPC only — if the server must see it, it is `field`.

## 2. Language coverage

| | C | C++ | Python | Node |
|---|---|---|---|---|
| field | ✅ | ✅ | ✅ | — |
| client | ✅ | ✅ | — (planned: `login`/`exchange` only, device-identity A14=B / A16=A; not implemented) | — (planned, not implemented) |
| link | ✅ | ✅ | ✅ | — |
| deck | ✅ | ✅ | ✅ | — |

Missing bindings are **not** "coming soon by default" — check the plan ledger before assuming.

## 3. Buffer contract (applies to every family)

- **Data-returning buffers carry `size_t* needed`** (the `client` family's list/stats/id calls).
  `cap` too small → `INVALID_ARG` **and** `*needed` receives the required byte count (including the
  NUL); nothing is partially written. On success `*needed` is also the required byte count (string
  length + NUL), not the copied length. `needed` may be NULL when you only care about success/failure.
- **String buffers either truncate or ask for room**, and the two families differ:
  `link` / `deck` / `field` `*_last_error` and `*_version` copy at most `len - 1` bytes and return OK
  (truncation), while the `client` family's `*_version` / `*_last_error` follow the `needed` contract
  above and return `INVALID_ARG` when the buffer is too small. These strings are short by construction;
  no payload ever travels through them.
- **Frames never travel through `buf/len`**. `link` delivers them through `on_frame`, `recv()`
  (a copy) or `recv_into(dst, cap)` (zero-copy into your buffer); `client` delivers through the frame
  callback. A new data API without `needed` is a bug, a new string API without it is fine.

## 4. Frame ownership (the two idioms)

- **Owning frame** (`mediaservo::link::Frame`, `recv()`): a copy you keep.
- **Borrowed view** (`mediaservo::link::FrameView`): valid only inside the callback, or — for
  `recv_into` — only until you reuse or free your own buffer. Never store one.
- `client`'s `mediaservo_client_frame_t` is borrowed for the callback's duration as well; keep a copy
  if you need it later.

## 5. Error channel

- `*_last_error(buf, len)` returns the **calling thread's** last error (per-thread, not
  process-wide). Two threads do not overwrite each other.
- `client` additionally has **handle-level** slots (`session_last_error`, `session_error`) for
  situations where one thread drives several sessions.
- **Asynchronous failures arrive as events**, never through `last_error` — the pump thread does not
  write it. If you need to react to a dropped connection, register the state/event callback.

## 6. C++ and Python ergonomics (shared shape)

- C++ wrappers are **move-only RAII**: the destructor closes, moves are defaulted, mistakes on a
  closed object return `Error{INVALID_ARG, "closed"}`, and every fallible call returns
  `Result<T> = tl::expected<T, Error>` (no exceptions cross the C ABI).
- Python mirrors the same objects, raises typed errors (`FieldError`/`LinkError`/`DeckError`, all
  `MediaServoError`), and every handle class supports `with` (closes on exit, does not swallow the
  exception that unwound the block).
- Registration calls are fallible (`on_event`, `on_frame`, `on_state`): ignoring the returned error
  means the callback is silently not live.
- **Cross-language note (deliberate)**: the *wrapper-level* "closed object" answer is not identical.
  C++ returns `Error{INVALID_ARG, "closed"}` (misuse of a wrapper), Python raises `ERR_STATE`
  (state-machine view, matching the C ABI's closed-handle answer). Branch on each language's own
  convention; do not copy codes across languages.