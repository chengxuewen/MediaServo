# docs/ui — UI design assets (structure + prototypes)

> Home of the web-portal-ui design exploration artifacts (parent plan `docs/plans/web-portal-ui/`,
> rulings P1/P2/P8). Design assets follow the product: they live in the submodule so an independent
> MediaServo clone is self-sufficient (P2). English-only per C49; UI copy is English (U2, zh deferred to i18n).

> **★ Authoritative iteration baselines (F14, 2026-12-21):** `prototypes/portal-unified.html` (v1.131) plus
> `prototypes/devices.html` (U1, owned only by auth-unification M5) are the two canonical prototypes; the
> older `w1-portal-shell`, `w2-live-wall`, `port-web-shell`, `port-admin-console` (and archive) are
> reference/history only. Version metadata and harness baselines follow `prototypes/CHANGELOG.md` and
> `.harness/results.json` actual records (do not quote historical version case counts as current).
>
> **Auth-unification target state (2026-12-21, AU-D14 + F2/F9/F14)**: the current portal prototype still
> reflects the old PSK/secret/simulated-login model; the merged auth UI review is re-opened for M5 (old
> B1–B5 approvals do not apply; B6 still pending). Target UI: no PSK card/secret flows, **no browser
> Admin Token save/paste/clear card**, device enrollment token/revoke/reset/rotate-key, OIDC login/logout
> states, HttpOnly Cookie session + Lax transaction cookie (no localStorage/`?token=`), dispatcher/admin
> permission states, loading/empty/error/403/429 states; English `lang=en` + audit time/timezone rule;
> a11y checklist (contrast, focus order, keyboard, live region, 200% zoom, reduced motion, CSV semantics);
> `devices.html` (U1) belongs only to M5. Prototype assets keep their own token set (not `--ms-*`;
> `check-tokens` covers `www` only). M6 also covers `www/apps/monitor`, shared `@mediaservo/client` auth
> defaults and `www/scripts/ui-conformance.mjs`.
>
> **Web UI 复审裁决（2026-12-23，§4.6/§7.3）**：UI-1 **B′**（侧栏 Administration 折叠组直列 Devices/Accounts/Access/Audit，按角色可见；Settings 进用户菜单/Admin hub；最多两层；移动抽屉）；UI-2 **A**（固定 4 角色 + 有效权限预览/变更断连提示 + scope 多选）；UI-3 **A**（`devices.html` U1 + 列表/待批准队列/3 区抽屉/Enroll tokens 全区）；UI-4 **A**（独立 `/login` 三模式 + 完整错误/过期状态 + Cookie 会话/服务端先失效登出）。M5 重开评审时按 `docs/plans/auth-unification/PLAN.md` §7.3 逐项验收。

> **M5 prototype update (2026-12-23)**: both authoritative prototypes now implement the
> auth-unification target state: `portal-unified.html` (B' navigation, standalone login,
> fixed-role effective permissions, Access tabs/4-state matrix, Audit, read-only Settings)
> and `devices.html` (U1 Devices page with pending queue, 3-section drawer, Enroll tokens
> single/bulk/TTL/pre-bound/one-time CSV/usage/revoke, reset-key/rotate-key guidance).
> Old v1.131 auth/secret/login cards are removed from the active views; see boards
> `portal-unified.md` and `devices.md` for UI-1..UI-4 mapping. M6 owns real implementation.


## Layout

| Path | Layer | What |
|---|---|---|
| `prototypes/*.html` | appearance | single-file offline HTML prototypes (P1 exploration carrier). No CDN / webfont / build; open directly in a browser. |
| `prototypes/archive/` ported pages | history (ported) | Earlier workbudy H5 console ports (`port-web-shell.html`, `port-admin-console.html`) are kept under `prototypes/archive/` as reference/history only; the live prototype is `prototypes/portal-unified.html`. |
| `prototypes/archive/` | history | superseded versions, kept not deleted (workbudy version discipline). |
| `prototypes/CHANGELOG.md` | history | per-version change log. |
| `boards/*.md` | structure | character/SVG wireframes + region annotations (the "what is on screen, in what order" layer). |

## Rules (borrowed from workbudy via web-portal-ui P8 — "borrow patterns, change boundaries")

- One token set, three orthogonal axes (`data-theme` / `data-density` / `data-surface`); 3-layer tokens
  (primitive → semantic → component), component layer never references primitives.
- Dual theme: admin light + dark both first-class; video letterbox dark in both.
- State grammar: **no state by hue alone** — every state carries a glyph (solid dot / 3-seg bar + numbers /
  hollow-ring-slash / triangle / block).
- No infinite animation; transitions ≤150ms; emergency entry 3 pulses then static.
- Video tiles radius 0; weights 400/600 only; system font stack; tabular-nums for telemetry.
- Prototypes are design assets, **not app code**: never enter `www/**`, never imported by the app,
  retire to `archive/` when the board lands in implementation (P1 guard).

## Design review loop (web-portal-ui P9)

Design exploration runs as an **interactive per-board review loop** — one board at a time:

`spec / PLAN + UI skill → agent draws one H5 board → preview + human review/comments → revise → user approves → write back docs/ui + ledger → next board`

- **One board at a time.** No skipping, no bundling several boards into one file; do not advance until the user approves.
- **Every board carries**: YAML sidecar (`board/surface/theme/density/refs/e2e_hooks/regions[]/open_questions[]`),
  region annotations A1…An → spec clauses, three states (empty/loading/error; session states for safety-critical screens),
  and its own open questions. Sidecar lives in `boards/<board>.md`.
- **Approval ledger** (in the parent plan §3f): per-board status `draft / in-review / approved`; skips/deferrals recorded explicitly.
- Board inventory: W1 shell (in-review) · W2 live · W3 intercom · W4 tower · W5 settings · W6 talk-session · W7 playback (P4-gated).
  W2–W5 are split out of the current W1 file as each enters the loop; W1 then slims to the pure shell.

## Status

Design exploration only. Implementation (`tokens.css`, `?mock=1`, `packages/shell`) lands in B1;
the UI design skill lands in R2 (web-portal-ui P1/P8). Gate closed until user opens B1.
