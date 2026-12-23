// M6 / M5 Settings: read-only configuration index + appearance. No login card,
// no admin bootstrap token paste/save, no PSK, no in-place config editing.
import { useEffect, useState } from 'react';
import { Button } from '@mediaservo/react';
import {
  fetchCapabilities,
  getConfigSummary,
  getHealth,
  type AdminConfigSummary,
  type AuthCapabilities,
} from '../api/client';
import { Check } from 'lucide-react';
import { useAuth } from '../hooks/useAuth';

const cardStyle = {
  background: 'var(--ms-color-surface)',
  border: '1px solid var(--ms-color-border)',
  borderRadius: 'var(--ms-radius-md)',
  padding: 'var(--ms-space-4)',
  marginBottom: 'var(--ms-space-3)',
} as const;

const cardTitle = {
  fontSize: 'var(--ms-font-size-sm)',
  fontWeight: 'var(--ms-font-weight-semibold)',
  margin: '0 0 var(--ms-space-2)',
} as const;

const descStyle = {
  fontSize: 'var(--ms-font-size-xs)',
  color: 'var(--ms-color-text-tertiary)',
  margin: '0 0 var(--ms-space-2)',
} as const;

const rowStyle = { display: 'flex', gap: 'var(--ms-space-2)', alignItems: 'center', flexWrap: 'wrap' } as const;

export default function Settings() {
  const { username, role, isAdmin } = useAuth();
  const [theme, setThemeState] = useState<string>(() => {
    try { return localStorage.getItem('msrv_theme') || 'light'; } catch { return 'light'; }
  });
  const [caps, setCaps] = useState<AuthCapabilities | null>(null);
  const [capsError, setCapsError] = useState<string | null>(null);
  const [config, setConfig] = useState<AdminConfigSummary | null>(null);
  const [configError, setConfigError] = useState<string | null>(null);
  const [version, setVersion] = useState<string>('');
  const [uptime, setUptime] = useState<number | null>(null);

  const applyTheme = (t: string) => {
    setThemeState(t);
    try { localStorage.setItem('msrv_theme', t); document.documentElement.dataset.theme = t; } catch { /* silent */ }
  };

  useEffect(() => { applyTheme(theme); /* initial apply */ // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    let alive = true;
    fetchCapabilities()
      .then((c) => { if (alive) setCaps(c); })
      .catch(() => { if (alive) setCapsError('Capabilities unavailable'); });
    getHealth()
      .then((h) => {
        if (!alive) return;
        setVersion(h.version ?? '');
        setUptime(typeof h.uptime_seconds === 'number' ? h.uptime_seconds : null);
      })
      .catch(() => { /* version hidden when /health unavailable */ });
    if (isAdmin) {
      getConfigSummary()
        .then((c) => { if (alive) setConfig(c); })
        .catch((e) => { if (alive) setConfigError(e instanceof Error ? e.message : 'Config unavailable'); });
    }
    return () => { alive = false; };
  }, [isAdmin]);

  return (
    <section>
      <h1 style={{ margin: '0 0 var(--ms-space-3)' }}>Settings</h1>

      <section style={cardStyle} aria-label="Appearance">
        <h2 style={cardTitle}>Appearance</h2>
        <p style={descStyle}>Theme applies to the whole console, including the monitor wall (stored as a UI preference; never a credential).</p>
        <div style={rowStyle} role="group" aria-label="Theme">
          <Button variant={theme === 'light' ? 'primary' : undefined} aria-pressed={theme === 'light'} data-theme-choice="light" onClick={() => applyTheme('light')}>Light</Button>
          <Button variant={theme === 'dark' ? 'primary' : undefined} aria-pressed={theme === 'dark'} data-theme-choice="dark" onClick={() => applyTheme('dark')}>Dark</Button>
        </div>
      </section>

      <section style={cardStyle} aria-label="Session">
        <h2 style={cardTitle}>Session</h2>
        <p role="status" style={{ color: 'var(--ms-color-text-secondary)', fontSize: 'var(--ms-font-size-sm)', margin: 0 }}>
          <Check size={14} /> Signed in as {username ?? '—'}{role ? ` [${role}]` : ''}
        </p>
        <p style={descStyle}>
          Browser sessions are held in an HttpOnly cookie; the CSRF token is memory-only. No token is stored in browser storage or URLs.
        </p>
      </section>

      <section style={cardStyle} aria-label="Authentication">
        <h2 style={cardTitle}>Authentication</h2>
        {capsError && <p role="alert" style={{ color: 'var(--ms-color-danger)', fontSize: 'var(--ms-font-size-sm)', margin: 0 }}>{capsError}</p>}
        {caps && (
          <dl style={{ display: 'grid', gridTemplateColumns: 'max-content 1fr', gap: '4px var(--ms-space-3)', margin: 0, fontSize: 'var(--ms-font-size-sm)' }}>
            <dt style={{ color: 'var(--ms-color-text-tertiary)' }}>Mode</dt><dd style={{ margin: 0 }}>{caps.auth_mode}</dd>
            <dt style={{ color: 'var(--ms-color-text-tertiary)' }}>Provider</dt><dd style={{ margin: 0 }}>{caps.provider_id ?? '— (local accounts)'}</dd>
            <dt style={{ color: 'var(--ms-color-text-tertiary)' }}>Provider health</dt><dd style={{ margin: 0 }}>{caps.health} ({caps.source})</dd>
            {config && (
              <>
                <dt style={{ color: 'var(--ms-color-text-tertiary)' }}>Session TTL</dt><dd style={{ margin: 0 }}>{config.session_ttl_secs}s</dd>
                <dt style={{ color: 'var(--ms-color-text-tertiary)' }}>OIDC session TTL</dt><dd style={{ margin: 0 }}>{config.oidc_session_ttl_secs}s</dd>
                <dt style={{ color: 'var(--ms-color-text-tertiary)' }}>TLS / secure cookies</dt><dd style={{ margin: 0 }}>{config.tls_enabled ? 'enabled' : 'disabled (HTTP)'}</dd>
                <dt style={{ color: 'var(--ms-color-text-tertiary)' }}>Insecure HTTP allowance</dt>
                <dd style={{ margin: 0, color: config.allow_insecure_http ? 'var(--ms-color-warning)' : undefined }}>
                  {config.allow_insecure_http ? 'enabled (dev only)' : 'disabled'}
                </dd>
              </>
            )}
          </dl>
        )}
        {configError && <p role="alert" style={{ color: 'var(--ms-color-danger)', fontSize: 'var(--ms-font-size-sm)', margin: 'var(--ms-space-2) 0 0' }}>{configError}</p>}
        <p style={{ ...descStyle, margin: 'var(--ms-space-2) 0 0' }}>
          OIDC provider configuration lives in <code>etc/oidc.yaml</code>; changes are made by an operator and require a restart. This page is read-only.
        </p>
      </section>

      <section style={cardStyle} aria-label="About">
        <h2 style={cardTitle}>About</h2>
        <p style={{ margin: 0, fontSize: 'var(--ms-font-size-sm)' }}>MediaServo Admin Dashboard{version ? ` v${version}` : ''}</p>
        {uptime !== null && (
          <p style={{ ...descStyle, margin: 'var(--ms-space-1) 0 0' }}>Server uptime: {Math.floor(uptime / 3600)}h {Math.floor((uptime % 3600) / 60)}m</p>
        )}
        <p style={descStyle}>Remote control scenario — monitor device streams, consumers, audio conference rooms, and vehicle status.</p>
      </section>
    </section>
  );
}
