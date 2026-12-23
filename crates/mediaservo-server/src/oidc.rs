//! Platform OIDC core contract (M4, provider-agnostic): `etc/oidc.yaml` schema,
//! fail-closed validation, issuer normalization, claims → cockpit role mapping and
//! device-scope rules (PLAN §3.5 / Rail C M4).
//!
//! This module is the pure/config layer (no network I/O): discovery/token exchange,
//! JWKS cache and session/logout wiring build on top of these validated types.

use std::collections::BTreeMap;
use std::path::Path;

use mediaservo_common::config::ServerConfig;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::roles::CockpitRole;

pub mod jwks;
pub mod logout;
pub mod provider;
pub mod runtime;
pub mod tokens;
pub mod transactions;

#[cfg(test)]
pub(crate) mod test_support;

pub const OIDC_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OidcConfig {
    pub schema_version: u32,
    pub provider_id: String,
    pub issuer: String,
    pub client_id: String,
    #[serde(default)]
    pub client_secret_env: Option<String>,
    #[serde(default)]
    pub client_secret_file: Option<String>,
    pub redirect_uri: String,
    #[serde(default)]
    pub post_logout_redirect_uris: Vec<String>,
    #[serde(default = "default_scopes")]
    pub scopes: Vec<String>,
    #[serde(default = "default_clock_skew")]
    pub clock_skew_secs: u64,
    #[serde(default)]
    pub allow_insecure_loopback_http: bool,
    pub access_token: AccessTokenConfig,
    #[serde(default)]
    pub jwks_cache: JwksCacheConfig,
    pub claims_mapping: ClaimsMapping,
    #[serde(default)]
    pub backchannel_logout: BackchannelLogoutConfig,
}

fn default_scopes() -> Vec<String> {
    vec!["openid".into(), "profile".into()]
}

fn default_clock_skew() -> u64 {
    60
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AccessTokenConfig {
    pub format: String,
    pub expected_audience: String,
    pub allowed_algs: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JwksCacheConfig {
    #[serde(default = "default_jwks_ttl")]
    pub ttl_secs: u64,
    #[serde(default = "default_jwks_max_stale")]
    pub max_stale_secs: u64,
    #[serde(default = "default_jwks_min_refresh")]
    pub min_refresh_interval_secs: u64,
    #[serde(default = "default_jwks_timeout")]
    pub timeout_secs: u64,
    #[serde(default = "default_jwks_max_bytes")]
    pub max_bytes: u64,
}

fn default_jwks_ttl() -> u64 {
    300
}
fn default_jwks_max_stale() -> u64 {
    3600
}
fn default_jwks_min_refresh() -> u64 {
    30
}
fn default_jwks_timeout() -> u64 {
    5
}
fn default_jwks_max_bytes() -> u64 {
    262_144
}

impl Default for JwksCacheConfig {
    fn default() -> Self {
        Self {
            ttl_secs: default_jwks_ttl(),
            max_stale_secs: default_jwks_max_stale(),
            min_refresh_interval_secs: default_jwks_min_refresh(),
            timeout_secs: default_jwks_timeout(),
            max_bytes: default_jwks_max_bytes(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BackchannelLogoutConfig {
    #[serde(default)]
    pub supported: bool,
    #[serde(default)]
    pub uri: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClaimsMapping {
    pub roles: Vec<ClaimSource>,
    pub role_values: BTreeMap<String, String>,
    pub device_scope: DeviceScopeConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClaimSource {
    pub claim: String,
    pub kind: String,
    #[serde(default)]
    pub ignore_values: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeviceScopeConfig {
    pub claim: String,
    pub kind: String,
    #[serde(default = "default_true")]
    pub optional: bool,
    pub item_pattern: String,
}

fn default_true() -> bool {
    true
}

/// Normalized issuer for exact comparison (single trailing slash trimmed; no query/fragment).
pub fn normalize_issuer(raw: &str) -> Result<String, String> {
    if raw.is_empty() || raw.contains('?') || raw.contains('#') {
        return Err("issuer must be a non-empty URL without query/fragment".into());
    }
    let trimmed = raw.trim_end_matches('/');
    if trimmed.is_empty() {
        return Err("issuer must not be empty".into());
    }
    Ok(trimmed.to_string())
}

fn is_loopback_host(host: &str) -> bool {
    matches!(host, "127.0.0.1" | "localhost" | "[::1]" | "::1")
}

fn split_url(raw: &str) -> Result<(&str, &str), String> {
    let (scheme, rest) = raw
        .split_once("://")
        .ok_or_else(|| format!("invalid URL (missing scheme): {raw}"))?;
    if rest.is_empty() || rest.contains('@') {
        return Err(format!("invalid URL: {raw}"));
    }
    Ok((scheme, rest))
}

pub(crate) fn validate_url_public(raw: &str, allow_loopback: bool, field: &str) -> Result<(), String> {
    let (scheme, rest) = split_url(raw)?;
    let host_port = rest.split('/').next().unwrap_or("");
    let host = if host_port.starts_with('[') {
        host_port.split(']').next().map(|h| format!("{h}]")).unwrap_or_default()
    } else {
        host_port.split(':').next().unwrap_or("").to_string()
    };
    match scheme {
        "https" => {
            if host.is_empty() {
                return Err(format!("{field}: missing host"));
            }
            Ok(())
        }
        "http" => {
            if !allow_loopback {
                return Err(format!(
                    "{field}: plain HTTP is allowed only with allow_insecure_loopback_http dev flag"
                ));
            }
            if !is_loopback_host(&host) {
                return Err(format!("{field}: plain HTTP must target a loopback host"));
            }
            Ok(())
        }
        other => Err(format!("{field}: unsupported scheme {other:?}")),
    }
}

fn glob_match(pattern: &str, value: &str) -> bool {
    let mut re = String::from("^");
    for ch in pattern.chars() {
        match ch {
            '*' => re.push_str(".*"),
            c => re.push_str(&regex::escape(&c.to_string())),
        }
    }
    re.push('$');
    Regex::new(&re).map(|r| r.is_match(value)).unwrap_or(false)
}

impl OidcConfig {
    pub fn from_file(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        Self::from_yaml(&text)
    }

    pub fn from_yaml(yaml: &str) -> Result<Self, String> {
        let cfg: Self = serde_yaml::from_str(yaml).map_err(|e| format!("oidc config parse: {e}"))?;
        cfg.validate()?;
        Ok(cfg)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != OIDC_SCHEMA_VERSION {
            return Err(format!(
                "oidc config: unsupported schema_version {} (want {OIDC_SCHEMA_VERSION})",
                self.schema_version
            ));
        }
        if self.provider_id.is_empty()
            || self.provider_id.len() > 64
            || !self
                .provider_id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        {
            return Err("oidc config: provider_id must be 1-64 chars [A-Za-z0-9._-]".into());
        }
        normalize_issuer(&self.issuer)?;
        validate_url_public(
            &self.issuer,
            self.allow_insecure_loopback_http,
            "issuer",
        )?;
        if self.client_id.trim().is_empty() {
            return Err("oidc config: client_id required".into());
        }
        match (&self.client_secret_env, &self.client_secret_file) {
            (Some(env), None) if !env.trim().is_empty() => {}
            (None, Some(file)) if !file.trim().is_empty() => {}
            (Some(_), None) | (None, Some(_)) => {
                return Err("oidc config: client_secret_env/file must be non-empty".into());
            }
            _ => {
                return Err(
                    "oidc config: exactly one of client_secret_env / client_secret_file is required"
                        .into(),
                );
            }
        }
        if self.redirect_uri.contains('#') {
            return Err("oidc config: redirect_uri must not contain a fragment".into());
        }
        validate_url_public(
            &self.redirect_uri,
            self.allow_insecure_loopback_http,
            "redirect_uri",
        )?;
        for uri in &self.post_logout_redirect_uris {
            validate_url_public(
                uri,
                self.allow_insecure_loopback_http,
                "post_logout_redirect_uri",
            )?;
        }
        if !self.scopes.iter().any(|s| s == "openid") {
            return Err("oidc config: scopes must include openid".into());
        }
        if self.access_token.format != "jwt" {
            return Err(
                "oidc config: access_token.format must be jwt (opaque/introspection rejected)"
                    .into(),
            );
        }
        if self.access_token.expected_audience.trim().is_empty() {
            return Err("oidc config: access_token.expected_audience required".into());
        }
        if self.access_token.allowed_algs.is_empty()
            || self
                .access_token
                .allowed_algs
                .iter()
                .any(|a| !matches!(a.as_str(), "RS256" | "ES256"))
        {
            return Err(
                "oidc config: access_token.allowed_algs must be a non-empty subset of [RS256, ES256]"
                    .into(),
            );
        }
        let j = &self.jwks_cache;
        if j.ttl_secs == 0
            || j.max_stale_secs < j.ttl_secs
            || j.min_refresh_interval_secs == 0
            || j.timeout_secs == 0
            || j.max_bytes == 0
        {
            return Err("oidc config: invalid jwks_cache bounds".into());
        }
        if self.backchannel_logout.supported {
            let uri = self.backchannel_logout.uri.as_deref().unwrap_or("");
            if !uri.starts_with('/') || uri.contains("://") {
                return Err(
                    "oidc config: backchannel_logout.uri must be a local absolute path when supported"
                        .into(),
                );
            }
        }
        self.claims_mapping.validate()?;
        Ok(())
    }

    pub fn normalized_issuer(&self) -> String {
        self.issuer.trim_end_matches('/').to_string()
    }

    /// Resolve the client secret from env or 0600 regular file (symlink refused).
    pub fn resolve_client_secret(&self) -> Result<String, String> {
        if let Some(env) = &self.client_secret_env {
            let v = std::env::var(env)
                .map_err(|_| format!("oidc client secret env {env} is not set"))?;
            if v.trim().is_empty() {
                return Err(format!("oidc client secret env {env} is empty"));
            }
            return Ok(v);
        }
        let path = Path::new(
            self.client_secret_file.as_deref().ok_or("oidc client_secret_file missing")?,
        );
        crate::secure_fs::check_private_file(path)?;
        let v = crate::secure_fs::read_private_file(path)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        let v = v.trim().to_string();
        if v.is_empty() {
            return Err(format!("{}: empty client secret", path.display()));
        }
        Ok(v)
    }
}

fn claim_value<'a>(claims: &'a Value, path: &str) -> Option<&'a Value> {
    let mut cur = claims;
    for seg in path.split('.') {
        cur = cur.get(seg)?;
    }
    Some(cur)
}

impl ClaimsMapping {
    fn validate(&self) -> Result<(), String> {
        if self.roles.is_empty() {
            return Err("oidc config: claims_mapping.roles must not be empty".into());
        }
        for src in &self.roles {
            if src.claim.trim().is_empty() {
                return Err("oidc config: roles claim name must not be empty".into());
            }
            if src.kind != "array" {
                return Err(format!(
                    "oidc config: roles claim {} kind must be array",
                    src.claim
                ));
            }
            if src.ignore_values.iter().any(|v| v.is_empty()) {
                return Err("oidc config: ignore_values must not contain empty strings".into());
            }
        }
        if self.role_values.is_empty() {
            return Err("oidc config: role_values must not be empty".into());
        }
        for (source, target) in &self.role_values {
            if source.trim().is_empty() {
                return Err("oidc config: role_values key must not be empty".into());
            }
            if !matches!(target.as_str(), "viewer" | "operator" | "admin" | "dispatcher") {
                return Err(format!(
                    "oidc config: role_values[{source}] -> {target:?} is not a target role"
                ));
            }
        }
        let ds = &self.device_scope;
        if ds.claim.trim().is_empty() || ds.kind != "array" {
            return Err("oidc config: device_scope must name an array claim".into());
        }
        let re = Regex::new(&ds.item_pattern)
            .map_err(|e| format!("oidc config: device_scope.item_pattern invalid: {e}"))?;
        if re.is_match("*") || re.is_match("a*b") {
            return Err("oidc config: device_scope.item_pattern must not allow wildcards".into());
        }
        Ok(())
    }

    /// Map provider claims to one cockpit role + validated device scope.
    pub fn map(
        &self,
        issuer: &str,
        cfg_issuer: &str,
        claims: &Value,
        account_vehicles: Option<&[String]>,
    ) -> Result<OidcPrincipal, String> {
        if normalize_issuer(issuer)? != normalize_issuer(cfg_issuer)? {
            return Err("oidc claims: issuer mismatch".into());
        }
        let subject = claims
            .get("sub")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .ok_or("oidc claims: missing sub")?
            .to_string();

        // First present roles claim wins (no fallback after a present claim fails).
        let mut mapped: Vec<CockpitRole> = Vec::new();
        let mut found_claim = false;
        for src in &self.roles {
            let Some(val) = claim_value(claims, &src.claim) else { continue };
            found_claim = true;
            let arr = val
                .as_array()
                .ok_or_else(|| format!("oidc claims: roles claim {} is not an array", src.claim))?;
            if arr.is_empty() {
                return Err(format!("oidc claims: roles claim {} is empty", src.claim));
            }
            for item in arr {
                let role = item
                    .as_str()
                    .ok_or_else(|| format!("oidc claims: roles claim {} has non-string", src.claim))?;
                if src.ignore_values.iter().any(|p| glob_match(p, role)) {
                    continue;
                }
                let target = self.role_values.get(role).ok_or_else(|| {
                    format!("oidc claims: unknown role value {role:?} (fail-closed)")
                })?;
                let parsed = CockpitRole::parse(target)
                    .ok_or_else(|| format!("oidc claims: invalid mapped role {target:?}"))?;
                if !mapped.contains(&parsed) {
                    mapped.push(parsed);
                }
            }
            break;
        }
        if !found_claim {
            return Err("oidc claims: no configured roles claim present (fail-closed)".into());
        }
        if mapped.is_empty() {
            return Err("oidc claims: no roles after ignore filter (fail-closed)".into());
        }
        // Fixed priority: admin > dispatcher > operator > viewer.
        let role = if mapped.contains(&CockpitRole::Admin) {
            CockpitRole::Admin
        } else if mapped.contains(&CockpitRole::Dispatcher) {
            CockpitRole::Dispatcher
        } else if mapped.contains(&CockpitRole::Operator) {
            CockpitRole::Operator
        } else {
            CockpitRole::Viewer
        };

        let scope = self.map_device_scope(claims)?;
        let vehicles = effective_vehicles(scope.as_deref(), account_vehicles)?;
        Ok(OidcPrincipal {
            issuer: normalize_issuer(issuer)?,
            subject,
            role,
            vehicles,
            matched_roles: mapped,
        })
    }

    fn map_device_scope(&self, claims: &Value) -> Result<Option<Vec<String>>, String> {
        let ds = &self.device_scope;
        let Some(val) = claim_value(claims, &ds.claim) else {
            if ds.optional {
                return Ok(None);
            }
            return Err(format!("oidc claims: device scope claim {} is required", ds.claim));
        };
        let arr = val
            .as_array()
            .ok_or_else(|| format!("oidc claims: device scope {} is not an array", ds.claim))?;
        if arr.is_empty() {
            return Err("oidc claims: device scope present but empty (fail-closed)".into());
        }
        let re = Regex::new(&ds.item_pattern)
            .map_err(|e| format!("oidc config: device_scope.item_pattern invalid: {e}"))?;
        let mut out = Vec::new();
        for item in arr {
            let s = item
                .as_str()
                .ok_or_else(|| "oidc claims: device scope has non-string item".to_string())?;
            if s.contains('*') || s.contains('?') || !re.is_match(s) {
                return Err(format!("oidc claims: invalid device scope item {s:?}"));
            }
            if !out.iter().any(|v| v == s) {
                out.push(s.to_string());
            }
        }
        Ok(Some(out))
    }
}

/// `None` = no scope claim (role-matrix default); `Some(list)` = narrowed allowlist.
/// A present scope is always intersected with account/API-key allowlists and must stay non-empty.
pub fn effective_vehicles(
    scope: Option<&[String]>,
    account_vehicles: Option<&[String]>,
) -> Result<Option<Vec<String>>, String> {
    let Some(scope) = scope else {
        return Ok(account_vehicles.map(|v| v.to_vec()));
    };
    if scope.is_empty() {
        return Err("device scope is empty".into());
    }
    let out: Vec<String> = match account_vehicles {
        Some(allowed) => scope.iter().filter(|v| allowed.contains(v)).cloned().collect(),
        None => scope.to_vec(),
    };
    if out.is_empty() {
        return Err("device scope ∩ account vehicles is empty".into());
    }
    Ok(Some(out))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OidcPrincipal {
    pub issuer: String,
    pub subject: String,
    pub role: CockpitRole,
    pub vehicles: Option<Vec<String>>,
    /// All mapped roles before fixed priority convergence (audit/diagnostic evidence).
    pub matched_roles: Vec<CockpitRole>,
}

/// Fail startup when OIDC settings also appear under server.yaml `auth.oidc`.
pub fn validate_no_server_conflict(cfg: &ServerConfig) -> Result<(), String> {
    if cfg.auth.oidc.is_some() {
        return Err(
            "server.yaml auth.oidc is a config conflict: OIDC settings live only in etc/oidc.yaml"
                .into(),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const VALID: &str = r#"
schema_version: 1
provider_id: "keycloak-dev"
issuer: "http://127.0.0.1:8080/realms/msrtc"
client_id: "mediaservo-backend"
client_secret_env: "MEDIASERVO_OIDC_CLIENT_SECRET"
redirect_uri: "http://127.0.0.1:9801/api/auth/oidc/callback"
post_logout_redirect_uris: ["http://127.0.0.1:9801/admin/login"]
scopes: ["openid", "profile"]
clock_skew_secs: 60
allow_insecure_loopback_http: true
access_token:
  format: "jwt"
  expected_audience: "mediaservo-api"
  allowed_algs: ["RS256", "ES256"]
claims_mapping:
  roles:
    - { claim: "ms_roles", kind: array }
    - claim: "realm_access.roles"
      kind: array
      ignore_values: ["offline_access", "uma_authorization", "default-roles-*"]
  role_values:
    "ms-viewer": "viewer"
    "ms-operator": "operator"
    "ms-admin": "admin"
    "ms-dispatcher": "dispatcher"
  device_scope:
    claim: "ms_device_scope"
    kind: array
    optional: true
    item_pattern: "^[A-Za-z0-9._:-]{1,64}$"
backchannel_logout: { supported: true, uri: "/api/auth/backchannel-logout" }
"#;

    fn cfg() -> OidcConfig {
        OidcConfig::from_yaml(VALID).unwrap()
    }

    #[test]
    fn valid_config_loads_and_normalizes_issuer() {
        let c = cfg();
        assert_eq!(c.provider_id, "keycloak-dev");
        assert_eq!(c.normalized_issuer(), "http://127.0.0.1:8080/realms/msrtc");
        assert_eq!(normalize_issuer("https://idp.example/realms/x/").unwrap(), "https://idp.example/realms/x");
    }

    #[test]
    fn schema_version_wrong_is_rejected() {
        let err = OidcConfig::from_yaml(&VALID.replace("schema_version: 1", "schema_version: 2"))
            .unwrap_err();
        assert!(err.contains("schema_version"), "{err}");
    }

    #[test]
    fn http_outside_loopback_rejected_even_with_dev_flag() {
        let y = VALID.replace("http://127.0.0.1:8080", "http://10.0.0.5:8080");
        assert!(OidcConfig::from_yaml(&y).unwrap_err().contains("loopback"));
    }

    #[test]
    fn plain_http_requires_explicit_dev_flag() {
        let y = VALID.replace("allow_insecure_loopback_http: true", "allow_insecure_loopback_http: false");
        assert!(OidcConfig::from_yaml(&y).unwrap_err().contains("allow_insecure_loopback_http"));
    }

    #[test]
    fn https_non_loopback_ok_without_dev_flag() {
        let y = VALID
            .replace("http://127.0.0.1:8080/realms/msrtc", "https://idp.example/realms/msrtc")
            .replace("http://127.0.0.1:9801/api/auth/oidc/callback", "https://ms.example/api/auth/oidc/callback")
            .replace("http://127.0.0.1:9801/admin/login", "https://ms.example/admin/login")
            .replace("allow_insecure_loopback_http: true", "allow_insecure_loopback_http: false");
        assert!(OidcConfig::from_yaml(&y).is_ok());
    }

    #[test]
    fn opaque_access_token_and_hs_alg_rejected() {
        let y = VALID.replace("format: \"jwt\"", "format: \"opaque\"");
        assert!(OidcConfig::from_yaml(&y).unwrap_err().contains("format must be jwt"));
        let y = VALID.replace("allowed_algs: [\"RS256\", \"ES256\"]", "allowed_algs: [\"HS256\"]");
        assert!(OidcConfig::from_yaml(&y).unwrap_err().contains("allowed_algs"));
        let y = VALID.replace("allowed_algs: [\"RS256\", \"ES256\"]", "allowed_algs: [\"none\"]");
        assert!(OidcConfig::from_yaml(&y).unwrap_err().contains("allowed_algs"));
    }

    #[test]
    fn bad_role_target_and_missing_openid_scope_rejected() {
        let y = VALID.replace("\"ms-admin\": \"admin\"", "\"ms-admin\": \"superuser\"");
        assert!(OidcConfig::from_yaml(&y).unwrap_err().contains("target role"));
        let y = VALID.replace("scopes: [\"openid\", \"profile\"]", "scopes: [\"profile\"]");
        assert!(OidcConfig::from_yaml(&y).unwrap_err().contains("openid"));
    }

    #[test]
    fn unknown_yaml_field_and_bad_jwks_bounds_rejected() {
        let y = VALID.replace("provider_id: \"keycloak-dev\"", "provider_id: \"keycloak-dev\"\nrogue_key: 1");
        assert!(OidcConfig::from_yaml(&y).is_err());
        let y = VALID.replace("clock_skew_secs: 60", "clock_skew_secs: 60\njwks_cache: { ttl_secs: 0 }");
        assert!(OidcConfig::from_yaml(&y).unwrap_err().contains("jwks_cache"));
    }

    #[test]
    fn client_secret_exactly_one_source() {
        let y = VALID.replace(
            "client_secret_env: \"MEDIASERVO_OIDC_CLIENT_SECRET\"",
            "client_secret_env: \"MEDIASERVO_OIDC_CLIENT_SECRET\"\nclient_secret_file: \"/tmp/x\"",
        );
        assert!(OidcConfig::from_yaml(&y).unwrap_err().contains("exactly one"));
    }

    #[test]
    fn server_config_auth_oidc_conflict_fails() {
        let mut sc = ServerConfig::default();
        assert!(validate_no_server_conflict(&sc).is_ok());
        sc.auth.oidc = Some(serde_yaml::Value::Mapping(Default::default()));
        assert!(validate_no_server_conflict(&sc).unwrap_err().contains("config conflict"));
    }

    #[test]
    fn ms_roles_priority_and_ignore_list() {
        let c = cfg();
        // first present claim = ms_roles; multiple legal roles converge admin > operator
        let p = c.claims_mapping
            .map(
                &c.issuer,
                &c.issuer,
                &json!({"sub":"u1","ms_roles":["ms-viewer","ms-operator","ms-admin"]}),
                None,
            )
            .unwrap();
        assert_eq!(p.role, CockpitRole::Admin);
        assert_eq!(p.subject, "u1");
        // realm_access fallback with Keycloak default roles ignored
        let p = c.claims_mapping
            .map(
                &c.issuer,
                &c.issuer,
                &json!({"sub":"u2","realm_access":{"roles":["offline_access","default-roles-msrtc","ms-dispatcher"]}}),
                None,
            )
            .unwrap();
        assert_eq!(p.role, CockpitRole::Dispatcher);
    }

    #[test]
    fn role_mapping_fail_closed_cases() {
        let c = cfg();
        for claims in [
            json!({"sub":"u","realm_access":{"roles":["offline_access","default-roles-msrtc"]}}),
            json!({"sub":"u","ms_roles":[]}),
            json!({"sub":"u","ms_roles":["ms-unknown"]}),
            json!({"sub":"u"}),
            json!({"sub":"u","ms_roles":"ms-admin"}),
            json!({"ms_roles":["ms-admin"]}),
        ] {
            assert!(c.claims_mapping.map(&c.issuer, &c.issuer, &claims, None).is_err(), "should fail: {claims}");
        }
    }

    #[test]
    fn issuer_mismatch_fails() {
        let c = cfg();
        let claims = json!({"sub":"u","ms_roles":["ms-viewer"]});
        assert!(c.claims_mapping.map("https://evil.example/realms/msrtc", &c.issuer, &claims, None).is_err());
    }

    #[test]
    fn device_scope_rules_and_intersection() {
        let c = cfg();
        // absent optional -> None scope
        let p = c.claims_mapping.map(&c.issuer, &c.issuer, &json!({"sub":"u","ms_roles":["ms-admin"]}), None).unwrap();
        assert_eq!(p.vehicles, None);
        // present empty -> fail closed
        let p = c.claims_mapping.map(&c.issuer, &c.issuer, &json!({"sub":"u","ms_roles":["ms-admin"],"ms_device_scope":[]}), None);
        assert!(p.is_err());
        // wildcard / bad item rejected
        for bad in ["*", "a*b", "bad id!", "x".repeat(65).as_str()] {
            let claims = json!({"sub":"u","ms_roles":["ms-admin"],"ms_device_scope":[bad]});
            assert!(c.claims_mapping.map(&c.issuer, &c.issuer, &claims, None).is_err(), "bad scope accepted: {bad}");
        }
        // non-string item rejected
        let p = c.claims_mapping.map(&c.issuer, &c.issuer, &json!({"sub":"u","ms_roles":["ms-admin"],"ms_device_scope":[7]}), None);
        assert!(p.is_err());
        // intersection with account vehicles must be non-empty
        let allowed = vec!["v1".to_string()];
        let claims = json!({"sub":"u","ms_roles":["ms-admin"],"ms_device_scope":["v1","v2"]});
        let p = c.claims_mapping.map(&c.issuer, &c.issuer, &claims, Some(&allowed)).unwrap();
        assert_eq!(p.vehicles, Some(vec!["v1".to_string()]));
        let claims = json!({"sub":"u","ms_roles":["ms-admin"],"ms_device_scope":["v9"]});
        assert!(c.claims_mapping.map(&c.issuer, &c.issuer, &claims, Some(&allowed)).is_err());
    }

    #[test]
    fn client_secret_file_requires_private_regular_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("secret");
        std::fs::write(&file, "s3cret\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        let y = VALID.replace(
            "client_secret_env: \"MEDIASERVO_OIDC_CLIENT_SECRET\"",
            &format!("client_secret_file: {:?}", file.to_str().unwrap()),
        );
        let c = OidcConfig::from_yaml(&y).unwrap();
        assert_eq!(c.resolve_client_secret().unwrap(), "s3cret");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
            assert!(c.resolve_client_secret().unwrap_err().contains("too open"));
        }
        let link = dir.path().join("link");
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&file, &link).unwrap();
            let y = VALID.replace(
                "client_secret_env: \"MEDIASERVO_OIDC_CLIENT_SECRET\"",
                &format!("client_secret_file: {:?}", link.to_str().unwrap()),
            );
            let c = OidcConfig::from_yaml(&y).unwrap();
            assert!(c.resolve_client_secret().unwrap_err().contains("symlink"));
        }
    }
}
