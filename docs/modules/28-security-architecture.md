# Security Architecture

> Status: current implementation notes + planned hardening (updated 2026-12-21; auth target state from auth-unification v3.0 AU-D1–AU-D17 + F1–F18, user-confirmed 2026-12-18/21, parent repo `docs/plans/auth-unification/PLAN.md` + `design.md`) | Consolidates: D116 (STRIDE-Lite) + D-SEC-01 (mTLS+TLS+audit) + D117 (E-Stop) + D130 (AuthProvider retired/deleted, design-state historical) + D298 (platform OIDC)

## Threat Model (STRIDE-Lite, D116)

| Category | Threat | Mitigation |
|----------|--------|------------|
| Spoofing | Peer identity forgery | JWT + mTLS |
| Tampering | Control command tampering | RTCDataChannel HMAC |
| Repudiation | Action denial | Audit logs |
| Info Disclosure | Signaling eavesdropping | TLS 1.3 |
| DoS | Signaling flooding | Rate limiting |
| Elevation | Privilege escalation | D88 RBAC |

## Authentication Architecture

```
Client → /api/auth/login (accounts.yaml) or /api/auth/exchange (API key) → HS256 JWT
       → REST protected routes: Authorization: Bearer <jwt>
       → WebSocket connect: PSK (server.yaml / MEDIASERVO_PSK) + device auth envelope
Platform mode: external OIDC provider contract (D298; design-state)
```

The implemented server does not use an embedded database; the `AuthProvider` trait does not exist in code and the abstraction is deleted in the target state (internal OIDC provider port only; PEP stays in MediaServo) — see `modules/05-auth-permissions.md`.

### Target state (auth-unification v3.0 AU-D1–AU-D17 + F1–F18; not implemented yet)

- **Two planes**: control plane (local accounts/API keys/OIDC user sessions) and device plane
  (per-device Ed25519 public-key identity; shared PSK retired in M3, no compatibility window).
- **Browser (F2/F3/F14/F16)**: BFF local session `__Host-ms_session` HttpOnly+Secure+
  SameSite=Strict+Path=/+no Domain (HTTP dev uses `ms_session_dev` + explicit dev flag);
  OIDC transaction cookie `__Host-ms_oidc_tx` HttpOnly+Secure+**SameSite=Lax**+short TTL+
  single-use; CSRF token issued by login/`GET /api/auth/session`, JS memory only,
  `X-CSRF-Token` + Origin/Fetch-Metadata; no JWT in localStorage/sessionStorage/URL; WS uses
  same-origin Cookie+Origin or `POST /api/auth/ws-ticket` (30s single-use session-bound),
  never `?token=` (M1–M5 legacy compat only explicit off-by-default flag); no browser Admin
  Token card; CSP/HSTS.
- **Local session (F3/F16)**: TTLs configurable `auth.session_ttl_secs` default 3600s /
  `auth.oidc.session_ttl_secs` default 900s; `auth_version` + API-key existence+latest role/
  record-version check; logout jti blacklist + bounded session/connection registry (`jti`,
  principal, OIDC `(iss,sub,sid)`, WS/SFU mappings); logout/password/role/account/key changes
  immediately delete sessions and drop WS/SFU; JWT `jwt_signing_keys` kid overlap ≥ max TTL+
  600s; `typ=sess|sdk|admin_once` + `iss/aud` constants; no refresh token (A13).
- **OIDC (F6/F10/F18)**: `auth.mode = local | oidc` mutually exclusive (`oidc` disables local
  password login; only specially flagged break-glass account may use emergency entry; API
  keys remain); `openidconnect` + `argon2` crates (no `axum-oidc`); `etc/oidc.yaml` sole
  authoritative path; ID token identity (aud contains client_id & extra aud trusted, azp if
  present, at_hash if present) / JWT access token only (opaque/introspection rejected; iss/
  expected audience/exp); RP-initiated (server-held/rebuildable id_token_hint) + back-channel
  logout (spec fields, jti replay persisted if present) terminate matching sessions/WS;
  single active provider; `AuthProvider` deleted (internal provider port).
- **Device (F6/F7/F8/F17)**: v2 domain-separated + length-prefixed signature including
  `u16be(len(server_audience))+server_audience`; challenge message `{auth_version:2, nonce,
  server_audience, expires/challenge_id}`; enrollment `prefix.secret` (≥128-bit, hashed at
  rest; precheck -> challenge -> verify -> lock recheck+atomic consume+commit; failures do not
  burn token; `--token-file|stdin` not argv; queue/challenge caps; plaintext HTTP rejected);
  revocation/reset immediately disconnects **server-side** WS/SFU/signaling sessions; local
  FrameBus/link IPC tokens D238 unchanged, bounded TTL/rotation + residual risk documented;
  lost-key reset = admin reset-key + `identity rotate-key` (keeps device_id) + enroll (enroll
  does not modify local files).
- **Storage/audit (F4/F15)**: single active instance enforced by OS-level exclusive lock
  (second instance/offline writer refused; CLI local channel/offline lock + unique-writer
  persisted jti ledger); serialized atomic YAML writes + per-file `schema_version: 1`;
  0600/0700 + `O_NOFOLLOW`/openat, over-permissive permissions refuse startup; reconcile with
  snapshot/precheck; encrypted backups with independent rotatable key + restore lock/precheck
  + RPO/RTO drill; audit append-only hash chain across rotation + keyed external checkpoint
  (key outside data dir) + tail-truncation detection + failure classification (security
  critical fail-closed, operational degrade counted+alerted).
- **Rate limiting/reverse proxy/threat model/supply chain (F18)**: default numeric matrix
  (login/exchange/enrollment/back-channel/capabilities/ws-ticket/break-glass/WS; IPv6 `/64`;
  bucket cap+LRU; exponential backoff auto-unlock; 429+Retry-After; configurable); trusted
  proxy allowlist + Forwarded/Origin allowlist + Caddy path tests; threat model entry
  deliverable for M1/M2/M4 with sign-off; supply-chain gates (cargo deny/SBOM/CVE/license/
  NOTICE/pnpm lock/Keycloak dev creds non-prod) seeded tests into milestone exits; three
  blocking CI jobs with repo/workflow ownership + written waiver; explicit ABI SOVERSION
  source; config path and info schemas.
- **ABI/errors (0.2.0, F12/F13)**: `PskAuthFailed 4003` retired; migration code **4014**
  frozen into CoreError/client error/TS/error docs/C ABI `mediaservo_err_t`; current facts
  missing role=4013 / unknown role=4011; single-source `MEDIASERVO_ABI_SOVERSION=1` read by
  CMake + all four C binding `build.rs`, SONAME/symlink/file checked; binding terminal matrix
  C/C++/Python/Node (+deck unchanged declaration); release tags `sdk-v*`/product release tag.

## JWT Token Lifecycle (current implementation; target changes in §Target state / AU-D3)

| Stage | Description | Config |
|-------|-------------|--------|
| Issuance (login) | `POST /api/auth/login` verifies `accounts.yaml` → HS256 JWT | exp is hardcoded to 12h (`admin.rs` `ttl = 12 * 3600`) |
| Issuance (API key) | `POST /api/auth/exchange` trades an API key for a JWT | `api_token_ttl_secs` (default 43200s = 12h) |
| Validation | HS256 verification on protected API requests; WS connect uses PSK + device auth | — |
| Refresh | **Not implemented** (no `/api/auth/refresh` route) | — |
| Revocation | **Not implemented for issued JWTs**; revoking an API key blocks future exchanges, while issued JWTs expire naturally | — |
| Rotation | JWT secret is changed in `server.yaml` + restart; no `kid`/dual-key coexistence is implemented yet | Manual |
| Password storage | `accounts.yaml` stores `sha256(username:password)` (unsalted SHA-256 — security debt; argon2 is planned, not implemented) | — |
| Secret constraint | `jwt_secret` and `admin_jwt_secret` must be equal for account auth to take effect (current code fails fast on mismatch; older docs said PSK fallback; target merges into `jwt_signing_keys`) | — |

## mTLS (planned Phase 2)

- Current: TLS termination via Caddy in the shipped container stack or built-in rustls when `tls.cert_path`/`tls.key_path` are configured (see module 19); no HTTP Basic Auth is implemented
- Planned Phase 2: bidirectional mTLS, encrypted peer-to-peer communication
- Certificates: X.509, ECDSA P-256, 90-day validity

## Certificate Lifecycle Management

Phase 1: self-signed CA + manual rotation. TLS certificates valid 90 days. Private key file mode 0600.
Phase 2: Let's Encrypt (ACME) auto-renewal, CRL revocation lists.
Trust chain: Root CA → Intermediate CA (optional Phase 2) → leaf certificate.

## Key Management

Key rotation policy:

| Key type | Rotation period | Coexistence window | Trigger |
|----------|-----------------|--------------------|---------|
| WS PSK (current implementation; retired M3 per AU-D1/F6 — historical only) | On demand | None (existing connections keep the PSK they connected with; no dual-key window) | Admin `POST /api/admin/psk` hot rotation (writes `server.yaml`) |
| JWT signing key (target `jwt_signing_keys` with kid) | Manual/runbook | Target: old+new key overlap ≥ max token TTL+600s | Edit `server.yaml` + restart |
| TLS private key | 90 days recommended | 0 (instant switch) | Manual/ACME; see module 19 |
| HMAC control-command key | 30 days recommended | Planned 1h replay window | Manual |
| Device admission (target: per-device Ed25519 + enrollment token; current code also supports Entry::Secret/PSK until M3) | Bounded TTL/rotation for local link tokens; reset-key/rotate-key | n/a | Device pubkey enrollment / revocation / rotate-key |
## Audit Event Schema

```json
{
  "event_id": "uuid",
  "timestamp": "ISO8601",
  "actor": "user_id | peer_id",
  "action": "login | room.create | peer.connect | admin.config | e-stop",
  "resource": "room_id | config_key",
  "result": "success | denied | error",
  "source_ip": "optional"
}
```

- Current: audit logs → stdout/stderr (captured in oxmgr `run/logs/*.log`)
- Future: queryable audit store (no SQLite database exists currently)

## WebSocket PSK Rotation (current implementation; PSK retired in M3 per AU-D1)

Current implementation:

- Seed: `MEDIASERVO_PSK` env value (or lifecycle bootstrap) is validated against 16-256 chars matching `[A-Za-z0-9_-]`; the runtime PSK is persisted in `server.yaml` and read at WS connect.
- Hot rotation: admin-only `GET/POST /api/admin/psk` validates the new value (8-128 chars, no whitespace) and updates memory via an `Arc<RwLock>`, writing back `server.yaml` first (disk-first, memory-second), then emits `AuditEvent::PskRotated` and warns that all hosts must sync the new PSK. Existing connections are not dropped; new connections use the new value.
- Planned (not implemented): dual-key coexistence (`MEDIASERVO_PSK_OLD`/24h overlap) and automatic periodic rotation.

### PSK Rotation Runbook

| Step | Action | Verification |
|------|--------|--------------|
| 0. Precondition | Confirm admin credentials and current PSK work | `GET /api/admin/psk` (admin only) |
| 1. Generate | `openssl rand -hex 32` (recommended 16-256 `[A-Za-z0-9_-]` chars to satisfy both seed and API rules) | Length 64 hex |
| 2. Rotate | Call `POST /api/admin/psk` as admin; `server.yaml` is written before memory updates | Response success + `PskRotated` audit event |
| 3. Sync hosts | Update each host's stored PSK and reconnect; existing connections are not dropped automatically | New connections authenticate; old ones fail on reconnect |
| 4. Rollback | Rotate back to the previous value through the same endpoint (no in-window dual-key rollback) | Connections recover after hosts sync |
| 5. Deployment seed | Production compose/env must not keep a default dev PSK; use `env_file`/secret injection | No committed default in production config |

> Length note: lifecycle env validation accepts 16-256 chars, while the hot-rotation API currently accepts 8-128; use 16-256 chars to satisfy both until the limits are unified.

## SFU Media-Plane Security (doc-audit M7)

> Current state [verified]: code located at sfu.rs:150/155-172/215/392-431; docs located at sfu-mediasoup-integration.md:27/120-154/170/250/266.

### Trust Boundary & Threat Model

STRIDE-Lite table extension (media-plane rows):

| Threat | Media-plane analogue | Mitigation |
|--------|----------------------|------------|
| Spoofing | A fake peer joining a room to push | DTLS fingerprint validation (inside mediasoup) + ICE credential ownership |
| Tampering | RTP tampering | SRTP integrity (default AES_CM_128_HMAC_SHA1_80, upgradable) |
| DoS | Port-surface abuse | WebRtcServer single-port convergence + ICE consent timeout (default 20s) |

### Transport/Produce/Consume Authorization Model

**Current state [verified]**: route-level authorization — the peer must be authenticated (signaling.rs:345 uses the session peer_id) + in the room (sfu.rs:302-303/359-360) + transport ownership validated (sfu.rs:414-422). **No role-level authorization**: the RoomJoin role is not stored in the session and the SFU path doesn't check it; any authenticated peer can produce or consume.

**Target [planned]**: inject role into SfuManager (host=produce-only / remote=consume-only); produce validates send-transport ownership, consume validates the producer is in the same room. Scheduled as a Phase 4 security item.

### DTLS Fingerprint Validation

- [Verified] connect_transport passes the client DtlsParameters (with fingerprint) to the mediasoup `transport.connect()` (sfu.rs:424); **fingerprint comparison is performed internally by mediasoup during the DTLS handshake**.
- [Planned] Application-layer policy: log fingerprint-hash audit events; reject new fingerprints after a role change.

### SRTP Suite Policy

- [Verified] Default suite AES_CM_128_HMAC_SHA1_80 (the mediasoup default; `WebRtcTransportOptions::new_with_server()` not configured).
- [Planned] Explicit specification (e.g. AEAD_AES_256_GCM) and downgrade policy.

### Port Exposure & Firewall (B1)

- **⚠️ [Verified] WebRtcServer 20000/udp was previously not published** — docker-compose.yml:6 and dev.yml:12 now have the `20000:20000/udp` mapping (doc-audit B1 fix, 2026-08-03).
- [Verified] 40000-40100/udp is needed only by the PlainTransport path (WebRtcTransport goes through WebRtcServer 20000); the Worker actually uses `WorkerSettings::default()` (sfu.rs:150), which contradicts sfu-mediasoup-integration.md:27's claimed rtcMinPort 40000 — the doc needs alignment.
- [Planned] `announced_address` config to support NAT deployments (currently None at sfu.rs:161).

### Audit Extensions

- [Verified] The existing AuditEvent (audit.rs:32-34) covers the signaling layer.
- [Planned] Audit events for SFU actions (produce/consume/connect).

## Rate Limiting (current implementation)

Only `/api/auth/login` and `/api/auth/exchange` are rate-limited: a tower-governor token bucket with 2 req/s refill and burst 5, using `GlobalKeyExtractor` (one global bucket for the whole service, not per-IP). There is no governor on `/admin/api/*` or general `/api/*`; the config `rate_limit` per-IP governor is currently commented out/disabled in `main.rs`.

| Surface | Limit | Scope |
|---------|-------|-------|
| `/api/auth/login` | 2 req/s refill, burst 5 | Global single bucket |
| `/api/auth/exchange` | 2 req/s refill, burst 5 | Global single bucket |
| `/admin/api/*` | Not rate-limited | — |
| Other `/api/*` | Not rate-limited | — |

> Security debt: a global bucket lets one client exhaust login capacity for everyone; per-IP limiting and admin-API throttling are backlog items.
> Target (auth-unification): per-IP login/exchange, enrollment issuance/redemption, back-channel logout, `/api/auth/capabilities`, and a dedicated break-glass bucket — see PLAN §8 / design.md (lands in M1/M4, not yet implemented).

## Phase Dependencies (backlog)

- Component framework `AuthComponent` (JWT + rate limiting): design-state, not implemented as a separate crate
- Admin Dashboard: login/logout/session-expiry UX
- mediasoup SFU: signaling-layer mTLS (planned)
