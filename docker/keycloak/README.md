# Keycloak dev profile (M4 OIDC)

Development-only fixture for `docker-compose.yml` profile `oidc-dev`. Do not ship
these credentials or image settings to production.

- Start: `docker compose --env-file .env --profile oidc-dev up -d keycloak`
  (requires `OIDC_DEV_ADMIN_PASSWORD`; binds `127.0.0.1:${OIDC_DEV_PORT:-8080}` only).
- Image: `quay.io/keycloak/keycloak:26.0.7` pinned by digest in `docker-compose.yml`.
- Realm import: `realm-msrtc.json` -> realm `msrtc`, client `mediaservo-backend`
  (confidential, auth-code + PKCE S256; dev client secret `mediaservo-oidc-dev-secret`),
  service-account client `mediaservo-device`, dedicated `ms_roles` / `ms_device_scope`
  user-attribute mappers.
- Dev users: `admin` (ms-admin), `operator` (ms-operator, scope v1), `viewer`
  (ms-viewer, scope v1), `dispatcher` (ms-dispatcher), plus `noroles` (no `ms_roles`;
  used to prove fail-closed callback rejection). Password for the dev users:
  `msrtc-dev-pass`. Users include email/first/last name and `requiredActions: []` so
  Keycloak 26 does not force VERIFY_PROFILE after login.
- Audience: client mapper `ms_api_audience` (`oidc-audience-mapper`, custom audience
  `mediaservo-api`) adds the expected audience to access tokens; ID token aud stays
  `mediaservo-backend`.
- `ms_roles` is intentionally the preferred clean claim; Keycloak default built-in
  roles (`default-roles-msrtc`, `offline_access`, `uma_authorization`) are covered by
  the server config ignore-list in `scripts/e2e-oidc-dev.sh`.
- Back-channel logout is optional: configure the client `backchannel.logout.url` to
  `http://127.0.0.1:9801/api/auth/backchannel-logout` when testing provider-initiated
  logout; the server endpoint is already wired.
- End-to-end check: `bash scripts/e2e-oidc-dev.sh` (used by CI job `oidc-dev-e2e`).
