# Devices — U1 authoritative prototype (M5)

> Surface: web (admin) · Theme: light default (+ dark) · Status: **U1 authoritative prototype, M5 delivered**
> Carrier: `../prototypes/devices.html` · Paired with: `../prototypes/portal-unified.html`
> Reference: parent `docs/plans/auth-unification/PLAN.md` §4.6 (UI-1..UI-4), §7.1–§7.3; `design.md` §1.2.

## Sidecar
```yaml
board: devices
surface: web-admin
theme: [light, dark]
density: [comfortable]
status: delivered-prototype
prototype: devices.html
version_source: /health (no hard-coded version)
pages: [devices, tokens]
e2e_hooks:
  - "#devSearch"
  - "#statusFilter"
  - "#typeFilter"
  - "#devBody"
  - "#devEmpty"
  - "#devError"
  - "#pendingBody"
  - "#deviceDrawer"
  - "#drTabs"
  - ".dr-tab"
  - "#drBody"
  - "#viewTokens"
  - "#tokCount"
  - "#tokTtl"
  - "#tokBound"
  - "#issueTokens"
  - "#tokErr"
  - "#tokBody"
  - "#tokenResultScrim"
  - "#tokenPlain"
  - "#tokenCopy"
  - "#tokenCsv"
  - "#tokenDone"
  - "#confirmScrim"
  - "#protoToggle"
  - "#roleSel"
  - "#listStateSel"
```

## Scope (U1)
- **Navigation (UI-1 B′)**: fixed groups Overview / Surveillance / Communication / Administration;
  Administration is a collapsible group listing Devices / Accounts / Access / Audit (admin-only);
  max two levels; Settings appears in the user menu/Admin hub reference; narrow screens use a
  drawer (`#navToggle`); no dead header buttons or hard-coded version.
- **Device list**: search (name/id/label), status filter (online / degraded / offline / pending /
  rejected / revoked), type filter, result count, empty/loading/error states via prototype controls.
  Revoked is displayed distinctly from offline.
- **Pending approval queue**: separate card listing pending devices with Review / Reject / Approve;
  rejected devices stay visible in the list and can be reviewed for re-approval.
- **Right-side drawer — exactly three sections**:
  1. `Overview`: status, type, last seen, enrollment source, read-only inventory, active server
     sessions, approve/reject/revoke/restore actions.
  2. `Identity & labels`: name, note, labels add/remove, immutable device ID/source, duplicate-name
     protection with `409 Conflict` inline error.
  3. `Credentials & sessions`: public-key short fingerprint, reset-key guidance
     (`POST /api/admin/devices/:id/reset-key`; host `identity rotate-key --token-file <path>` or
     `--stdin`; never pass key/token in argv), revoke/restore. Revocation/reset wording states
     server-side active WebSocket / SFU media / signaling sessions disconnect immediately, and
     local FrameBus/link tokens are not remotely revocable (residual-risk window until local
     expiry/rotation).
- **Enroll tokens area**: single/bulk mode (count validated 1–50, single = exactly 1), TTL 1h–7d,
  optional pre-bound device select, active/used/expired/revoked states, usage snapshot (uses/max,
  expires), revoke with confirmation, visible `--token-file|--stdin` delivery guidance.
  One-time plaintext result modal lists token IDs + plaintext only in memory, with close protection
  (Esc/X/backdrop/Close prompt confirm if not copied/downloaded) and CSV download
  (`token_id,token,expires_at,bound_device` with CSV escaping). Plaintext cannot be re-displayed.
- **Removed flows**: no "provided secret" registration form, no pre-shared-key/PSK card or text,
  no Admin bootstrap token paste card. Device enrollment uses one-time enroll tokens; device
  credentials are public-key based.
- **Accessibility / i18n**: `lang="en"`, light default (`data-theme="light"`), visible labels,
  aria-labels on controls, tabs with roving tabindex + arrow keys, drawer focus trap/Esc,
  modal focus trap/Esc, `role="status"`/`aria-live` for counts and results, `role="alert"` for
  errors, focus-visible outlines, reduced-motion media query.

## Accepted UI mappings
| Ruling | Mapping in `devices.html` |
|---|---|
| UI-1 B′ | sidebar groups + collapsible admin group + mobile drawer; no dead buttons; version from `/health` |
| UI-2 A | admin-only device actions; role control demonstrates viewer/operator/dispatcher/admin gating (no admin writes for dispatcher) |
| UI-3 A | full list/filter/pending queue/3-section drawer/Enroll tokens single+bulk/TTL/pre-bind/one-time result close protection+CSV/usage snapshot/revoke/reset-key & rotate-key guidance/revocation disconnect wording + local link residual risk; no provided secret/PSK |
| UI-4 A | sign-out in user menu; role change reflects gated surfaces (login/session view lives in `portal-unified.html`) |

## Verification
- `python3 html.parser` tag-balance check: clean (0 errors, empty stack).
- `node --check` on extracted inline script: clean.
- Headless Chromium smoke: nav groups, device rows/pending queue, 3 drawer tabs, duplicate-name 409,
  token count validation `51` rejected, issue modal opens with plaintext, close protection confirm,
  CSV download, close after acknowledge, admin group hidden when switched to operator; zero
  console errors.
