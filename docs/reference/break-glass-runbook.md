# Break-glass emergency access runbook (M4 / AU-D17 / F5)

Use only when the OIDC provider is unavailable or all normal admin access is lost.
A break-glass account is a dedicated local admin marked `break_glass: true` in
`etc/accounts.yaml`; normal local admins are always rejected by this path.

## Policy

- One dedicated emergency account (no new role; actor is `admin`).
- Two carriers (user picks one):
  1. **One-time browser credential** (self-contained, single use, TTL <= 15 min).
  2. **Short-lived one-time token** from `admin break-glass token` (JWT
     `typ=admin_once`, single use) or a static env token with an explicit
     `MEDIASERVO_BREAK_GLASS_TOKEN_EXPIRES_AT` (recommended TTL <= 15 min; hard
     max 24 h).
- Every successful use requires a 4–200 character `reason`, writes audit
  (`break_glass_used`; denials as `break_glass_denied`) and sends an
  out-of-band alert (`webhook` / `syslog` / `SMTP`). Alert failures are audited
  as `break_glass_alert_failed`.
- Dedicated rate limit bucket: 3 requests burst, refill 3/min per client.
- Credentials/tokens are single use. Reissue after every use (rotation).
- Drill at least every 90 days and record the review below.
- This path is not a hidden-URL security control; it is enforced by the
  dedicated account flag and independent route.

## Setup (maintenance window; server stopped for account changes)

```bash
# 1. Create the dedicated emergency admin (password policy 12..256 chars).
MEDIASERVO_BREAK_GLASS_PASSWORD='<high-entropy password>' \
  mediaservo-server admin break-glass create --username break-glass --dir /opt/mediaservo

# 2. Rotate its password later (invalidates existing sessions).
MEDIASERVO_BREAK_GLASS_PASSWORD='<new password>' \
  mediaservo-server admin break-glass password --username break-glass --dir /opt/mediaservo

# 3. Mint a one-time browser credential (stdout = token, stderr = notice).
mediaservo-server admin break-glass credential --username break-glass --ttl 900 --dir /opt/mediaservo

# Or mint a short-lived one-time token (works while the server is running via the local admin socket).
mediaservo-server admin break-glass token --username break-glass --ttl 900 --dir /opt/mediaservo

# Revoke unused browser credentials.
mediaservo-server admin break-glass revoke --username break-glass --dir /opt/mediaservo
```

## Emergency login

`POST /api/auth/break-glass` with JSON:

```json
{"username": "break-glass", "secret": "<credential-or-token>", "carrier": "credential", "reason": "IdP outage - restoring service"}
```

`carrier` is `credential` or `token` (optional; omitted = try the carriers in
order). Success returns a normal admin session cookie + `csrf_token`
(`expires_in_secs: 900`, `break_glass: true`); the credential/token cannot be
replayed.

## Out-of-band alerts (server env)

Configure at least one sink; each retries 3 times with exponential backoff +
jitter and records per-sink failure in audit.

| Sink | Variables |
|---|---|
| Webhook (JSON POST; `X-MS-Alert-Signature: sha256=<hmac-sha256(secret, body)>`) | `MEDIASERVO_BREAK_GLASS_WEBHOOK_URL`, optional `MEDIASERVO_BREAK_GLASS_WEBHOOK_SECRET` |
| Syslog (`udp://host:port` or `tcp://host:port`, RFC5424-style line) | `MEDIASERVO_BREAK_GLASS_SYSLOG_ADDR` |
| SMTP relay (plain host:port; relay-only, configure a local authenticated relay when needed) | `MEDIASERVO_BREAK_GLASS_SMTP_ADDR`, `MEDIASERVO_BREAK_GLASS_SMTP_FROM`, `MEDIASERVO_BREAK_GLASS_SMTP_TO` |
| Static env token carrier (optional; requires expiry) | `MEDIASERVO_BREAK_GLASS_TOKEN` (>=32 chars), `MEDIASERVO_BREAK_GLASS_TOKEN_EXPIRES_AT` (unix secs) |

## If the IdP is down

Existing OIDC sessions remain valid until their local `exp` (default 900 s);
new OIDC logins fail closed. Use break-glass to restore access or fix the
provider, then rotate the break-glass credential/token and revoke the emergency
session when done.

## 90-day drill record template

- Date / owner:
- Scenario (provider stopped / DNS / JWKS stale / admin lockout):
- Account + carrier used (never record the secret):
- Reason string used:
- Audit events observed (`break_glass_used`, denial cases, alert failures):
- Alert sink(s) received + latency:
- Session revoked after drill (`POST /api/auth/logout`):
- Credential/token rotated:
- Follow-ups / owner / due date:
