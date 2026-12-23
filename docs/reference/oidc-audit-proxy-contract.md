# OIDC provider audit proxy — minimal contract (M4 / MD16)

Optional deployment component for forwarding identity-provider and server auth
events to an external SIEM. **The local MediaServo audit log remains the
security source of truth**; a provider/proxy outage must never block auth or
erase local evidence.

## Source of truth (server)

- Local audit is append-only JSONL (`run/audit/audit.log`, 0600) with monotonic
  sequence + SHA-256 hash chain + HMAC checkpoint (M1), written synchronously on
  the auth request path (`audit::log_event`).
- Required local events for OIDC/break-glass:
  - `auth_failure` (login disabled in OIDC mode, callback rejection, invalid
    logout token, break-glass denial),
  - `auth_success` (local/OIDC session issuance; `peer_id` = subject),
  - `break_glass_used` (username, carrier, reason, peer),
  - `break_glass_alert_failed` (sink, detail).
- Secrets never enter audit fields: provider client secret, authorization code,
  access/ID/logout tokens, break-glass credential/token, session cookie, CSRF
  token and passwords are excluded.

## Optional provider audit proxy contract

If an operator deploys a provider audit proxy/forwarder, it MUST:

1. Be **out-of-band and non-blocking**: server auth decisions do not depend on
   proxy availability; proxy failure logs locally and does not change responses.
2. Be **append-only and untrusted input**: forwarded events are hints only; the
   server MUST NOT accept authorization decisions, role grants, session
   revocation, or break-glass actions from a proxy payload. Revocation/logout
   uses signed OIDC back-channel logout tokens (`/api/auth/backchannel-logout`)
   or local sessions.
3. Preserve correlation fields where available: `event`, `result`, `actor`/
   `subject` (non-secret principal), `issuer/provider_id`, timestamp, and
   `source=provider-proxy`; never include raw tokens.
4. Authenticate to the server/SIEM (mTLS/token as deployment allows) and bound
   payload size; the server's own provider endpoints remain rate-limited.

## Minimum verification

- Integration test asserts local audit records OIDC callback success and
  forged back-channel failures even when no provider audit proxy is configured,
  and serialized events contain no raw provider tokens.
- Deployment smoke should verify local audit persists across restart and
  verification reports intact hash chain; proxy absence is a normal mode.
