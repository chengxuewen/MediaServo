# Auth & Permissions Reference

> MediaServo provides dual-mode authentication: Local (standalone deployment) and platform mode (`auth.mode = local | oidc`).
>
> **Implementation status**: §1–§6 are design-state (no AuthProvider/OIDC code in crates yet;
> the implemented surface is accounts.yaml + HS256 JWT, see
> `crates/mediaservo-server/src/accounts.rs`). §7 dev switches are implemented.
> **Target state source of truth**: parent repo `docs/plans/auth-unification/PLAN.md` v3.0 (§3/§4, AU-D1–AU-D17 + F1–F18, user-confirmed 2026-12-18/21; phases: initial JWT/SDK/client + device identity, stage 3 AccessBase integration) + `design.md`; this module doc mirrors the target contract and will be updated per milestone.
> **Note**: no runtime `AuthProvider` trait exists; `AuthProvider` as an abstraction is deleted (F10/F24) — internal OIDC provider port only, PEP stays in MediaServo. The historical trait sketch below is kept only for context.

---

## 1. AuthProvider Modes

```rust
#[async_trait]
trait AuthProvider: Send + Sync {
    async fn login(&self, credential: &Credential) -> Result<User, AuthError>;
    async fn validate(&self, token: &str) -> Result<User, AuthError>;
}
```

Two planned implementations (design-state):
- **Local**: embedded account store + Argon2id + local session, used in standalone deployment
- **Platform mode**: external OIDC provider (D298, supersedes the D57 gRPC design);
  LDAP/AD stays behind the provider as user federation — MediaServo never talks LDAP directly

`AuthProvider` abstraction is deleted (F10/F24; no such trait exists in `crates/`): MediaServo remains the PEP and enforces the 4-role matrix + device scope itself; OIDC is an internal provider port (authorization-code exchange, ID token verify, access-token claims extraction, logout) that only supplies identity/claims. Local mode: Argon2id PHC + local session; OIDC mode: BFF local session, provider tokens never leave server memory.

---

## 2. Dual-Mode Comparison

| Dimension | Local (standalone) | Platform mode |
|-----------|--------------------|---------------|
| **User storage** | Embedded account store (`accounts.yaml`, Argon2id + `auth_version`) | Delegated to the OIDC provider (PDP) |
| **Authentication** | Local session / Bearer JWT (HttpOnly `__Host-` cookie + CSRF for browser; Bearer for SDK/CLI) | OIDC authorization code + PKCE/state/nonce → backend exchange/validation → MediaServo local BFF session cookie (provider tokens stay server-side) |
| **Permissions** | Local role matrix | claims → 4 roles + device scope via configurable mapping dictionary (PEP stays in MediaServo; fail-closed) |
| **Config** | `auth.mode: "local"` | `auth.mode: "oidc"` (single active provider) |
| **Scenario** | Standalone deployment | Docker platform module |
| **Device plane** | Ed25519 per-device public key + one-time enrollment token (shared PSK retired in M3, AU-D1) | Same — independent of control-plane mode |

Modes are mutually exclusive (AU-D7). In `oidc` mode local password login is disabled except
the dedicated break-glass path; API-key machine credentials remain available in both modes.
Config field names/values are design-state; final naming lands at implementation time (v1 formal
schema:`schema_version: 1` + `claims_mapping` + `jwks_cache`, see PLAN §3.5).

---

## 3. Permission Model

```typescript
interface Permission {
  // Feature switches
  capabilities: {
    streaming:    { push: boolean; pull: boolean };
    remote:       { control: boolean; controllable: boolean };
    conference:   { host: boolean; join: boolean };
    surveillance: boolean;
    teleop:       { operator: boolean; vehicle: boolean };
  };

  // Quota limits
  quotas: {
    max_streams:    number;        // Max stream count
    max_bitrate:    number;        // Max bitrate (kbps)
    max_resolution: "720p" | "1080p" | "4k";
    max_duration:   number;        // Max session duration (seconds)
  };

  // License
  license: {
    type:        "trial" | "standard" | "enterprise";
    expires_at:  string;          // ISO 8601
    features:    string[];        // Premium feature list
  };
}
```

---

## 4. Permission Flow

```
Client SDK starts
       ↓
Pulls the permission config from the backend
       ↓
Caches locally
       ↓
License Manager validates before each pipeline operation
```

---

## 5. Reference Model

Analogous to Synology DSM: MediaServo installed as a Docker module on a host platform, using the host platform's user/permission system (like Jira installed on a Synology using DSM's LDAP accounts).


## 6. OIDC Provider Contract (D298, supersedes D57)

> Design-state. The former private gRPC contract (D57) is retired by D298: a private
> per-platform protocol internalizes ecosystem adaptation cost (one adapter per platform);
> standard OIDC lets any compliant provider plug in. AccessBase is one provider instance,
> not the contract itself; per auth-unification (2026-12-18) initial phases do JWT/SDK/client
> + standard OIDC, while overall accounts/auth/audit AccessBase integration is a later
> phase 3 (gated by license/API evidence, non-blocking for earlier phases). Adjudication
> ledger and open items: parent repo `docs/plans/auth-unification/PLAN.md` (AU-D15);
> historical `docs/plans/oidc-provider-contract/PLAN.md`.

When MediaServo runs in platform-module mode, human authentication is delegated to an
external OIDC Provider. MediaServo remains the **PEP** (policy enforcement point): the
provider decides identity facts (PDP), MediaServo translates claims and enforces every
operation itself.

### Login Flow (hosted redirect)

```
Browser → /api/auth/oidc/login → server creates one-time state/nonce/PKCE(S256) in bounded
        transaction table (TTL 5–10 min, single-use) + __Host-ms_oidc_tx Cookie
        (HttpOnly+Secure+SameSite=Lax+Path=/, short TTL)
        → redirect to provider /authorize (scopes; exact redirect_uri; loopback HTTP only
          with explicit dev flag)
        → user authenticates at the provider (MFA/SSO per provider capability)
        → callback (?code&state[&iss]): validate state + iss (RFC 9207 if provided)
        → MediaServo backend exchanges code for tokens (secret from env/0600 ordinary file,
          no symlink; never logged)
        → validate ID token (identity: aud contains client_id & extra aud trusted, azp if
          present, at_hash if present) + JWT access token (v1 only; JWKS signature, iss,
          configured expected audience, exp; opaque tokens rejected) → claims mapping
        → issue MediaServo local session cookie __Host-ms_session
          (HttpOnly+Secure+SameSite=Strict+Path=/; HTTP dev uses ms_session_dev + explicit flag)
        → local session TTL auth.oidc.session_ttl_secs default 900s; session registry records
          (iss,sub,sid,jti) + active WS/SFU connections
```

- No provider UI is embedded (no iframe); provider-exclusive consoles are deep links (new tab).
- Token exchange happens backend-to-backend; provider tokens stay in server memory, never in
  the browser. Browser uses the local session Cookie + CSRF (AU-D2): CSRF token issued by
  login/`GET /api/auth/session`, held in JS memory only, sent as `X-CSRF-Token` + Origin/
  Fetch-Metadata; never localStorage/sessionStorage/URL.
- ID token is used for login identity only; access token is used only server-side for
  role/device-scope claims; local session is issued before authorization (AU-D6/F10).
- Single active provider in v1; identity key is `(iss, sub)` — never email/username;
  `etc/oidc.yaml` is the sole authoritative config path (server.yaml `auth.oidc` or missing
  file in oidc mode => startup failure).

### Token Validation & Revocation

- **Mandatory baseline**: short local session TTL (`auth.oidc.session_ttl_secs` default 900s;
  local account `auth.session_ttl_secs` default 3600s) + local JWKS signature verification —
  zero per-request network cost. If the provider is down, issued sessions remain valid until
  expiry; core enforcement never depends on provider liveness. No refresh token (A13).
- **Revocation (F3)**: local logout invalidates the server-side session (jti revocation list)
  and disconnects the principal's active WS/SFU; password/role/account/key changes bump
  `auth_version` / per-request key record-version+existence checks and immediately delete
  sessions + drop active WS/SFU; bounded active-session/connection registry stores jti,
  principal, OIDC `(iss,sub,sid)` and mappings; WS lifetime bounded by session exp.
- **OIDC logout**: RP-initiated logout (`end_session_endpoint`, server-held/rebuildable
  `id_token_hint`, state, exact registered `post_logout_redirect_uri`, local session
  invalidated first) plus Back-Channel Logout when the provider declares support.
  Back-channel follows OIDC spec: validate `iss/aud/exp/iat`, `sub|sid` at least one,
  required `events` member, no `nonce`; `typ=logout+jwt` if present, missing handled per
  provider contract/test; `jti` replay check persisted when present; terminates matching
  local sessions and active WS/SFU. Lost notifications or provider downtime degrade to the
  baseline — worst case is one TTL window, never a full lockout (degraded = break-glass).

### Claims Mapping (configurable dictionary)

- Provider config declares `claims_mapping`: ordered role claim paths + `role_values`
  dictionary + optional `device_scope` claim path. Default template reads dedicated clean
  `ms_roles` first; native provider claims (e.g. `realm_access.roles`) may be configured with
  an explicit `ignore_values` list for known provider built-ins (Keycloak defaults such as
  `offline_access`, `uma_authorization`, `default-roles-*`). Filtering only ignores built-in
  defaults — never grants permission. `role_values` may only map to the 4 target roles;
  invalid config refuses to load.
- Mapping target = the 4 server-authoritative roles (`roles.rs`: viewer/operator/
  dispatcher/admin) + device scope. `roles` takes the first present claim; after ignore
  filtering, unknown values / missing role claims / empty arrays = **fail-closed on all
  channels (REST + WS)**.
- Multiple valid roles converge by fixed priority (`admin > dispatcher > operator > viewer`)
  with an audit/diagnostic record (explicit rule, not silent downgrade).
- `device_scope` (when present) is a non-empty string array; each item matches
  `^[A-Za-z0-9._:-]{1,64}$` (vehicle/device ID, no wildcard); present-but-empty or invalid =
  fail-closed; absent = role-matrix default. It narrows **all roles** (including
  admin/dispatcher) and intersects with account/API-key `vehicles`; empty intersection denies
  all channels. Claims values absent vs empty for `vehicles`: omitted = role default,
  explicit empty array = no vehicle access.
- Access token/provider contract (v1): only JWKS-verifiable JWT access tokens supported
  (opaque tokens/introspection fail-closed); `expected_audience` configurable (not forced to
  equal client_id); alg allow-list default RS256/ES256 configurable narrower, never none/HS*.
- Expressiveness loss is explicit: policies beyond the 4-role + device-scope model are
  "unsupported here + reason", never silently dropped.

### Health & Capabilities

- `/api/auth/capabilities` is a public, rate-limited schema endpoint returning
  `{schema_version, provider_id|null, auth_mode, health: reachable|degraded|unreachable,
  checked_at, source: live|stale|unknown}`; `/health` includes `version`; UI derives 4 states
  (active/delegated/degraded/absent-gated) via the truth table in PLAN §7.1.

### Break-glass & Audit

- Break-glass identity = a **specially flagged** local emergency admin account
  (`break_glass: true` / isolated config; no new role outside the matrix); in `oidc` mode
  ordinary local admin passwords must not use this entry (F5). Q17 dual carrier:
  state-driven pre-provisioned one-time browser credential + short-lived CLI/env token
  (`admin bootstrap` only when account table is empty; `admin token issue` requires subject
  exists+admin; default 900s, max 86400s; one-time jti by unique writer).
- Every break-glass use requires a reason, writes local append-only audit (never depends on
  the provider audit pipeline) and triggers out-of-band alerting (webhook/SMTP/syslog with
  retry and failure recording); dedicated rate limit, short TTL (≤15 min recommended),
  credential rotation after use, ≥90-day drill + post-mortem; hiding the entry is noise
  reduction only, not a security control.
- The audit query surface proxies the provider audit API (no dual storage); the core
  security audit ring stays local (hash chain across rotation + keyed external checkpoint +
  tail-truncation check; security-critical write failures fail-closed, operational degrade
  with counter+alert).

### Data Plane (target, AU-D1)

- Device admission uses per-device Ed25519 public-key identity + one-time enrollment token
  (`prefix.secret`, hashed at rest; flow = read-only precheck -> challenge -> verify
  signature -> lock recheck + atomic consume + register commit; failures do not burn token;
  `enroll --token-file|stdin`, never argv); shared PSK retired in M3. Revocation/reset
  immediately disconnects server-side WS/SFU/signaling sessions; local FrameBus/link IPC
  tokens (D238) unchanged, bounded TTL/rotation + residual risk documented (F6). Lost key
  reset: admin reset-key + host `identity rotate-key` (keeps device_id) + enroll (enroll does
  not modify local files, F17). Current implementation still accepts PSK until M3 — see PLAN
  §5 Rail B.

### Pins (host shell responsibility)

- Image digest (customer-supplied; the provider image is never distributed with the
  product), discovery/OpenAPI contract version, claim schema version.

### MediaServo Permission Enum (design-state vocabulary)

Feature-level vocabulary for future PEP checks (design-state historical; not the target
authorization model). The authoritative model today is the 4-role matrix + device scope
(`roles.rs`); the provider never maps strings to roles — MediaServo maps claims to roles
itself (see Claims Mapping above):

| Permission | Description |
|------------|-------------|
| `RemoteDesktop.Connect` | Initiate a remote desktop connection |
| `RemoteDesktop.Host` | Run as the controlled end |
| `Streaming.Start` | Start pushing a stream |
| `Streaming.Stop` | Stop pushing a stream |
| `Teleop.Connect` | Remote-control connection |
| `Teleop.Control` | Send control commands |
| `Conference.Create` | Create a meeting room |
| `Conference.Join` | Join a meeting room |
| `Conference.Record` | Record a meeting |
| `Surveillance.View` | View surveillance feeds |
| `Admin.Manage` | Backend administration permission |


## 7. Dev Switches (dev-only; production MUST leave them unset)

Two explicit dev-convenience switches relax production safety defaults. Both are
**config-first** (`server.yaml` fields survive tree rebuilds) with an **env
override that wins**. Production keeps both absent; the image also strips dev
placeholder accounts at build time and the startup guard refuses to run with
them unless explicitly allowed.

| Switch | Config field | Env (canonical) | OFF (default = production) | ON (dev) |
|---|---|---|---|---|
| Dev credentials | `allow_dev_credentials` | `MEDIASERVO_ALLOW_DEV_CREDENTIALS=1` | Startup guard PANICS on the known placeholder accounts (`admin123`/`dispatch123`/`operator123`) — the instance refuses to boot until they are replaced | Placeholders are accepted; a startup WARN lists them by name (never silent) |
| Device auto-enroll | `allow_dev_enroll` | `MEDIASERVO_ALLOW_DEV_ENROLL=1` | Unknown devices land in the manual approval queue (web UI) | Unknown devices auto-register after public-key verification passes; startup WARN notes the relaxed policy |

Notes:
- `ALLOW_DEV_ENROLL` (unprefixed) is a **deprecated alias** during the migration
  window; using it still works but logs a deprecation WARN. Its removal (with the
  whole auto-enroll switch) is scheduled for M3 / 0.2.0 per auth-unification AU-D16
  (M1 must not break it); until then it remains functional in the migration window.
- Defense in depth for the delivery artifact: `gate-prod-compose-safety` fails if
  the production `docker-compose.yml` sets any `ALLOW_DEV*` toggle or references
  dev credential files. The startup guard remains the PRIMARY net (covers every
  launch path, not just compose).
- The placeholder detection matches **password hashes**, not usernames (a real
  account named `admin` with a strong password is not flagged).
