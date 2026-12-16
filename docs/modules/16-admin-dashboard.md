# 16. Admin Dashboard

> Status: implementation notes + design-state details (updated 2026-12-16) | Related decisions: D197 (supersedes D87 scope for Server admin), D136 Phase 1b | Phase label: plan.md Phase 4 (formerly D136 Phase 1b)

## Architecture Overview

React 18 + internal `@mediaservo/ui` + lucide-react + CSS Modules SPA (Vite; `www/apps/admin`), embedded into the Server binary via rust-embed. D197 limits D87's React + Ant Design choice to the client GUI; the Server admin panel is zero-dependency lightweight.

```
┌──────────────────────────────────────┐
│  Server                              │
│  ┌────────────────────────────────┐  │
│  │  Gateway Component (:9800)     │  │
│  │  /admin/api/* → REST → Admin   │  │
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
| Auth | JWT Bearer (HS256; no Basic Auth fallback implemented) | D88 RBAC/roles |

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

### GET /admin/api/dashboard
```json
{ "active_rooms": 12, "connected_peers": 34, "cpu_pct": 45.2, "mem_mb": 256 }
```

### GET /admin/api/rooms
```json
{ "rooms": [{ "id": "...", "name": "Vehicle-01", "peers": 2, "status": "active" }] }
```

### POST /api/auth/login
```json
{ "username": "admin", "password": "..." }
→ { "token": "eyJ...", "expires_at": "..." }
```

## Auth Guard Flow

```
User → LoginPage → POST /api/auth/login → JWT token (12h hardcoded TTL)
     → Dashboard → React Router guard → validate JWT → render
     → 401 → redirect to /login
```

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
