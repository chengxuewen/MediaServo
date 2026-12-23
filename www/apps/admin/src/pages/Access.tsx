import { useEffect, useState } from 'react';
import { useSearchParams } from 'react-router-dom';
import { Button } from '@mediaservo/react';
import ApiKeys from './ApiKeys';
import { accessStateCopy, deriveAccessState, fetchCapabilities, type AuthCapabilities, type AccessUiState } from '../api/client';

const TABS = [
  { id: 'keys', label: 'Keys' },
  { id: 'provider', label: 'Provider & SSO' },
  { id: 'break-glass', label: 'Break-glass' },
] as const;

const stateToneColor: Record<'ok' | 'info' | 'warn' | 'muted', string> = {
  ok: 'var(--ms-color-success)',
  info: 'var(--ms-color-info, var(--ms-color-primary))',
  warn: 'var(--ms-color-warning)',
  muted: 'var(--ms-color-text-muted)',
};

function ProviderPanel() {
  const [caps, setCaps] = useState<AuthCapabilities | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let alive = true;
    fetchCapabilities()
      .then((c) => { if (alive) setCaps(c); })
      .catch((e) => { if (alive) setError(e instanceof Error ? e.message : 'Capabilities unavailable'); });
    return () => { alive = false; };
  }, []);

  const state: AccessUiState | null = caps ? deriveAccessState(caps) : null;
  const copy = state ? accessStateCopy(state) : null;

  return (
    <section aria-label="Provider and SSO">
      <h2 style={{ margin: '0 0 var(--ms-space-2)', fontSize: 'var(--ms-font-size-md)' }}>Provider &amp; SSO</h2>
      <p role="note" style={{ color: 'var(--ms-color-text-tertiary)', fontSize: 'var(--ms-font-size-xs)', margin: '0 0 var(--ms-space-3)' }}>
        Derived from <code>/api/auth/capabilities</code> (PLAN §7.1 F18 truth table). AccessBase integration remains gated; this build does not claim it is active.
      </p>
      {error && <p role="alert" style={{ color: 'var(--ms-color-danger)' }}>{error}</p>}
      {!caps && !error && <p role="status">Loading provider status…</p>}
      {caps && copy && state && (
        <>
          <div
            role="status"
            data-access-state={state}
            style={{
              border: '1px solid var(--ms-color-border)',
              borderLeft: `4px solid ${stateToneColor[copy.tone]}`,
              borderRadius: 'var(--ms-radius-md)',
              padding: 'var(--ms-space-3)',
              marginBottom: 'var(--ms-space-3)',
              background: 'var(--ms-color-surface)',
            }}
          >
            <strong>{copy.title}</strong>
            <p style={{ margin: 'var(--ms-space-1) 0 0', fontSize: 'var(--ms-font-size-sm)', color: 'var(--ms-color-text-secondary)' }}>{copy.detail}</p>
            {state === 'degraded' && (
              <p role="alert" style={{ margin: 'var(--ms-space-2) 0 0', fontSize: 'var(--ms-font-size-sm)', color: 'var(--ms-color-warning)' }}>
                Existing local sessions remain valid. Emergency access is available through the dedicated break-glass account on the login page.
              </p>
            )}
          </div>
          <dl style={{ display: 'grid', gridTemplateColumns: 'max-content 1fr', gap: '4px var(--ms-space-3)', margin: 0, fontSize: 'var(--ms-font-size-sm)' }}>
            <dt style={{ color: 'var(--ms-color-text-tertiary)' }}>auth_mode</dt><dd style={{ margin: 0 }}>{caps.auth_mode}</dd>
            <dt style={{ color: 'var(--ms-color-text-tertiary)' }}>provider_id</dt><dd style={{ margin: 0 }}>{caps.provider_id ?? '—'}</dd>
            <dt style={{ color: 'var(--ms-color-text-tertiary)' }}>health</dt><dd style={{ margin: 0 }}>{caps.health}</dd>
            <dt style={{ color: 'var(--ms-color-text-tertiary)' }}>source</dt><dd style={{ margin: 0 }}>{caps.source}</dd>
            <dt style={{ color: 'var(--ms-color-text-tertiary)' }}>checked_at</dt>
            <dd style={{ margin: 0 }}>{new Date(caps.checked_at * 1000).toISOString().replace('T', ' ').slice(0, 19)} UTC</dd>
          </dl>
          <p role="note" style={{ color: 'var(--ms-color-text-tertiary)', fontSize: 'var(--ms-font-size-xs)', marginTop: 'var(--ms-space-3)' }}>
            Provider configuration lives in <code>etc/oidc.yaml</code> (edited by an operator, not in the browser). Local audit remains the security source of truth.
          </p>
        </>
      )}
    </section>
  );
}

function BreakGlassPanel() {
  return (
    <section aria-label="Break-glass">
      <h2 style={{ margin: '0 0 var(--ms-space-2)', fontSize: 'var(--ms-font-size-md)' }}>Break-glass</h2>
      <p style={{ fontSize: 'var(--ms-font-size-sm)', color: 'var(--ms-color-text-secondary)', maxWidth: 720 }}>
        Emergency access uses a dedicated <code>break_glass: true</code> admin account managed on the server by CLI.
        Sign in from the dedicated entry on <code>/login</code> with a one-time credential, a short-lived one-time CLI token, or the operator-provisioned environment token plus an explicit reason (4–200 chars).
      </p>
      <ul style={{ fontSize: 'var(--ms-font-size-sm)', color: 'var(--ms-color-text-secondary)', lineHeight: 1.6 }}>
        <li>Every attempt is audited (<code>break_glass_used</code> / <code>break_glass_denied</code>) and alerts operators (webhook / syslog / SMTP).</li>
        <li>Browser credentials are single-use and expire within 15 minutes; the resulting session is short-lived (15 minutes).</li>
        <li>Ordinary local admin accounts are rejected by the break-glass endpoint, including in OIDC mode.</li>
        <li>Credentials and tokens are never displayed in the Web UI. Use the server CLI on the host (see <code>docs/reference/break-glass-runbook.md</code>) and rotate/revoke after an incident.</li>
      </ul>
      <p role="note" style={{ color: 'var(--ms-color-text-tertiary)', fontSize: 'var(--ms-font-size-xs)' }}>
        Rate limit: 3 attempts per minute. This panel is informational; the emergency entry is on the login page and stays available when the provider is unreachable.
      </p>
    </section>
  );
}

export default function Access() {
  const [params, setParams] = useSearchParams();
  const requested = params.get('tab');
  const initial = TABS.some((t) => t.id === requested) ? (requested as string) : 'keys';
  const [tab, setTab] = useState(initial);

  useEffect(() => {
    if (requested && TABS.some((t) => t.id === requested)) setTab(requested);
  }, [requested]);

  const select = (id: string) => {
    setTab(id);
    const next = new URLSearchParams(params);
    next.set('tab', id);
    setParams(next, { replace: true });
  };

  return (
    <section>
      <h1 style={{ margin: '0 0 var(--ms-space-3)' }}>Access</h1>
      <div className="hub-tabs" role="tablist" aria-label="Access">
        {TABS.map((t) => (
          <button
            key={t.id}
            role="tab"
            id={`access-tab-${t.id}`}
            aria-selected={tab === t.id}
            aria-controls={`access-panel-${t.id}`}
            className={tab === t.id ? 'hub-tab active' : 'hub-tab'}
            onClick={() => select(t.id)}
          >
            {t.label}
          </button>
        ))}
      </div>
      <div role="tabpanel" id={`access-panel-${tab}`} aria-labelledby={`access-tab-${tab}`}>
        {tab === 'keys' && <ApiKeys />}
        {tab === 'provider' && <ProviderPanel />}
        {tab === 'break-glass' && <BreakGlassPanel />}
      </div>
      <div style={{ marginTop: 'var(--ms-space-4)' }}>
        <Button size="sm" variant="ghost" onClick={() => window.location.assign('/admin')}>Back to Admin hub</Button>
      </div>
    </section>
  );
}
