# 16. Admin Dashboard

> Status: implementation notes + design-state details (updated 2026-12-21; target-state auth changes from parent `docs/plans/auth-unification/PLAN.md` v3.0 AU-D2/AU-D5/AU-D14 + F2/F9/F14/F16, not implemented yet) | Related decisions: D197 (supersedes D87 scope for Server admin), D136 Phase 1b | Phase label: plan.md Phase 4 (formerly D136 Phase 1b)

## Architecture Overview

React 18 + internal `@mediaservo/ui` + lucide-react + CSS Modules SPA (Vite; `www/apps/admin`), embedded into the Server binary via rust-embed. D197 limits D87's React + Ant Design choice to the client GUI; the Server admin panel is zero-dependency lightweight.

```
┌──────────────────────────────────────┐
│  Server                              │
│  ┌────────────────────────────────┐  │
│  │  Gateway Component (:9800)     │  │
│  │  /api/admin/*  → REST → Admin  │  │
│  │  /admin/*      → SPA fallback  │  │
│  │  /health       → Monitor       │  │
│  └────────────────────────────────┘  │
│              │                       │
│  ┌───────────▼────────────────────┐  │
│  │  rust-embed: admin-ui/dist/    │  │
│  └────────────────────────────────┘  │
└──────────────────────────────────────┘
```

## Technology Stack

| Layer | Choice | Notes |
|-------|--------|-------|
| Framework | React 18 | D197; verified in `www/apps/admin/package.json` |
| Component library | `@mediaservo/ui` + lucide-react + CSS Modules | Internal design system; no Ant Design dependency |
| Build | Vite | Fast HMR + tree-shaking |
| State management | React state + workspace packages (no TanStack Query dependency currently) | See `www/apps/admin/package.json` |
| Routing | react-router-dom v6 | SPA routing |
| Embedding | rust-embed | Compile-time embedding of dist/ |
| Auth | JWT Bearer (current implementation; target: BFF local session `__Host-` HttpOnly Cookie + CSRF, no localStorage/`?token=`, WS Cookie+Origin or one-time ticket) | D88 RBAC/roles; auth-unification AU-D2 |

## Route Design

| Path | Component | Permission |
|------|-----------|------------|
| `/` | Dashboard | read |
| `/rooms` | Rooms (session list) | read |
| `/rooms/:id` | RoomDetail (session detail) | read |
| `/sessions` | SessionLog (event log) | read |
| `/settings` | Settings | write |
| `/login` | LoginPage | — |

## Admin API Contract (JSON)

### GET /api/admin/dashboard
```json
{ "active_rooms": 12, "connected_peers": 34, "cpu_pct": 45.2, "mem_mb": 256 }
```

### GET /api/admin/rooms
```json
{ "rooms": [{ "id": "...", "name": "Vehicle-01", "peers": 2, "status": "active" }] }
```

### POST /api/auth/login (current implementation; target browser response carries no body token)
```json
{ "username": "admin", "password": "..." }
→ Set-Cookie: __Host-ms_session (HttpOnly+Secure+SameSite=Strict+Path=/) + session metadata/CSRF; no token body; Cache-Control: no-store
```
(SDK/CLI explicit entry returns `typ=sdk` Bearer token; browser response never contains a body token; 12h hardcoded TTL is replaced by `auth.session_ttl_secs` default 3600 / `auth.oidc.session_ttl_secs` default 900.)

## Auth Guard Flow

```
User → LoginPage → POST /api/auth/login → JWT token (12h hardcoded TTL)
     → Dashboard → React Router guard → validate JWT → render
     → 401 → redirect to /login
```

Target state (auth-unification v3.0 AU-D2/AU-D3/AU-D5/AU-D14 + F2/F3/F9/F14/F16 + UI-1–UI-4; lands in M1/M4/M5/M6):
- Browser never stores tokens in localStorage/sessionStorage/URL; server issues
  HttpOnly+Secure+SameSite=Strict+Path=/ `__Host-ms_session` Cookie (HTTP dev uses
  `ms_session_dev` + explicit dev flag) + CSRF token held only in JS memory (issued by login/
  `GET /api/auth/session`, sent via `X-CSRF-Token` + Origin/Fetch-Metadata); WebSocket uses
  same-origin Cookie+Origin or `POST /api/auth/ws-ticket` (30s single-use session-bound
  ticket; never `?token=`; M1–M5 legacy query compat only via explicit off-by-default flag,
  removed in M6). OIDC transaction cookie is a separate `__Host-ms_oidc_tx` HttpOnly+Secure+
  SameSite=Lax+Path=/ short-TTL single-use cookie.
- Session TTLs configurable: local `auth.session_ttl_secs` default 3600s, OIDC local session
  `auth.oidc.session_ttl_secs` default 900s; server-side revocation (`auth_version`, jti
  blacklist, active session/connection registry) immediately drops WS/SFU on logout/password/
  role/account/key changes; login supports local or OIDC per `auth.mode` (single active
  provider); browser response has no token body and all auth responses `no-store`.
- Role-gated navigation per PLAN §7.2 explicit endpoint×role matrix: dispatcher sees listed
  operations read views + `POST /api/admin/evidence`; accounts/apikeys/audit/config/OIDC/
  enrollment/pending metadata/evidence list+download are admin-only; unlisted endpoints deny.
- No PSK card/secret UI and **no browser Admin Token save/paste/clear card** in target state
  (initialization is local bootstrap; emergency is dedicated break-glass path); device
  enrollment token / revoke / reset / rotate-key flows in `devices` UI (U1 belongs to M5
  only). Old UI prototype approvals B1–B5 are not carried over.
- Web UI re-review rulings (2026-12-23 PLAN §4.6/§7.3): navigation UI-1 **B'** (sidebar Administration lists Devices/Accounts/Access/Audit by role, Settings in user menu/Admin hub, max two levels, mobile drawer); accounts/roles UI-2 **A** (fixed 4 roles + effective-permission preview/role-change disconnect warning + searchable scope multi-select); devices UI-3 **A** (`devices.html` U1 + list/pending queue/3-section drawer/Enroll tokens); login UI-4 **A** (standalone `/login` three modes + error/expired states + server-side invalidation before logout).
- M6 scope includes `www/apps/monitor`, shared `www/packages/client` auth defaults and
  `www/scripts/ui-conformance.mjs` (no localStorage token, no `?token=`); M6 removes M3's
  temporary legacy device-route compatibility aliases.
- UI baseline: English `lang=en`, audit time/timezone display rule, a11y checklist
  (contrast, focus order, keyboard, live region, 200% zoom, reduced motion, CSV semantics);
  UI README allows two canonical prototypes `portal-unified.html` + `devices.html`.

## rust-embed Integration

- Vite build → `admin-ui/dist/`
- Cargo build: the `rust-embed` macro embeds dist/ into the binary
- Gateway C7: `admin/*` routes → static file fallback (index.html)

## Phase Dependencies

| Dependency | Phase | Notes |
|------------|-------|-------|
| Gateway Component (C7) | Implemented surface | Routing + JWT middleware |
| AuthComponent (C8) | Implemented surface (not a separate crate) | login/validate API (`/api/auth/login`, `/api/auth/exchange`) |
| MonitorComponent | Implemented | /health + /ready + /stats + /metrics |
| User persistence | Implemented file-based | `accounts.yaml` (no SQLite; D89 database design not implemented) |

## Implementation Plan (plan.md Phase 4)

- A1: Vite + React scaffolding
- A2: Routing + Auth Guard
- A3: UI layout using internal `@mediaservo/ui` package (not Ant Design; D197)
- A4: Dashboard API
- A5: Rooms page
- A6: Sessions page
- A7: Settings page
