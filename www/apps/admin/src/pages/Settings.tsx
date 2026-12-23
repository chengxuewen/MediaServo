// W4: account login + admin bootstrap token management. The legacy pre-shared
// key card was removed in 0.2.0 (device identity / JWT auth). The AccessBase
// provider layer is deferred (M4).
import { useState } from 'react';
import { Button, Confirm, Input } from '@mediaservo/react';
import { setToken, clearToken, hasToken, login, getRole, getUsername } from '../api/client';
import { Check } from 'lucide-react';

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

const monoStyle = { fontFamily: 'var(--ms-font-family-mono)' } as const;

const chipStyle = {
  display: 'inline-block',
  padding: '0 var(--ms-space-2)',
  border: '1px solid var(--ms-color-border)',
  borderRadius: 'var(--ms-radius-full)',
  fontSize: 'var(--ms-font-size-xs)',
  color: 'var(--ms-color-text-secondary)',
} as const;

export default function Settings() {
  const [username, setUsernameInput] = useState('');
  const [password, setPassword] = useState('');
  const [token, setTokenInput] = useState('');
  const [saved, setSaved] = useState(hasToken());
  const [showSaved, setShowSaved] = useState(false);
  const [loginError, setLoginError] = useState<string | null>(null);
  // V20: theme lives here (single source of truth) — the monitor wall applies it.
  const [theme, setThemeState] = useState<string>(() => { try { return localStorage.getItem('msrv_theme') || 'light'; } catch { return 'light'; } });
  const applyTheme = (t: string) => {
    setThemeState(t);
    try { localStorage.setItem('msrv_theme', t); document.documentElement.dataset.theme = t; } catch { /* silent */ }
  };
  const [loggingIn, setLoggingIn] = useState(false);
  const [clearOpen, setClearOpen] = useState(false);
  const currentUser = getUsername();
  const currentRole = getRole();

  const handleLogin = async () => {
    if (!username.trim() || !password) return;
    setLoggingIn(true);
    setLoginError(null);
    try {
      const resp = await login(username.trim(), password);
      setToken(resp.token);
      setUsernameInput('');
      setPassword('');
      setSaved(true);
      setShowSaved(true);
    } catch (e) {
      setLoginError(e instanceof Error ? e.message : 'Login failed');
    } finally {
      setLoggingIn(false);
    }
  };

  const handleSave = () => {
    if (token.trim()) {
      setToken(token.trim());
      setTokenInput('');
      setSaved(true);
      setShowSaved(true);
    }
  };

  const handleClear = () => {
    clearToken();
    setSaved(false);
    setShowSaved(false);
    setClearOpen(false);
  };

  return (
    <section>
      <h1 style={{ margin: '0 0 var(--ms-space-3)' }}>Settings</h1>

      <section style={cardStyle} aria-label="Appearance">
        <h2 style={cardTitle}>Appearance</h2>
        <p style={descStyle}>Theme applies to the whole console, including the monitor wall.</p>
        <div style={rowStyle} role="group" aria-label="Theme">
          <Button variant={theme === 'light' ? 'primary' : undefined} aria-pressed={theme === 'light'} data-theme-choice="light" onClick={() => applyTheme('light')}>Light</Button>
          <Button variant={theme === 'dark' ? 'primary' : undefined} aria-pressed={theme === 'dark'} data-theme-choice="dark" onClick={() => applyTheme('dark')}>Dark</Button>
        </div>
      </section>

      <section style={cardStyle} aria-label="Account Login">
        <h2 style={cardTitle}>Account Login</h2>
        <p style={descStyle}>Sign in with a cockpit account (viewer / operator / dispatcher / admin). The token is stored locally; role-aware views apply.</p>
        {currentUser && (
          <p role="status" style={{ color: 'var(--ms-color-success)', fontSize: 'var(--ms-font-size-sm)', margin: '0 0 var(--ms-space-2)' }}>
            <Check size={14} /> Signed in as {currentUser}{currentRole ? ` [${currentRole}]` : ''}
          </p>
        )}
        <div style={rowStyle}>
          <Input placeholder="username" aria-label="Username" value={username} onChange={(e) => setUsernameInput(e.target.value)} style={{ flex: '0 0 160px' }} />
          <Input type="password" placeholder="password" aria-label="Password" value={password} onChange={(e) => setPassword(e.target.value)} style={{ flex: '0 0 160px' }} />
          <Button variant="primary" disabled={loggingIn} disabledReason="Signing in…" onClick={handleLogin}>
            {loggingIn ? 'Signing in...' : 'Login'}
          </Button>
        </div>
        {loginError && <p role="alert" style={{ color: 'var(--ms-color-danger)', fontSize: 'var(--ms-font-size-sm)' }}>{loginError}</p>}
      </section>

      <section style={cardStyle} aria-label="Admin bootstrap token">
        <h2 style={cardTitle}>Admin bootstrap token</h2>
        <p style={descStyle}>Paste the admin JWT from the server startup output (--create-admin-token). Save masks the value; Clear invalidates the local copy.</p>
        <div style={{ ...rowStyle, marginBottom: 'var(--ms-space-2)' }}>
          <span style={chipStyle}>{saved ? 'saved' : 'empty'}</span>
        </div>
        <div style={rowStyle}>
          <Input
            mono
            placeholder="eyJhbGciOiJIUzI1NiIs..."
            aria-label="Admin bootstrap token"
            value={token}
            onChange={(e) => setTokenInput(e.target.value)}
            style={{ flex: '1 1 220px' }}
          />
          <Button variant="primary" onClick={handleSave}>Save</Button>
          {saved && <Button onClick={() => setClearOpen(true)}>Clear</Button>}
        </div>
        {showSaved && (
          <p role="status" style={{ color: 'var(--ms-color-success)', fontSize: 'var(--ms-font-size-sm)' }}>
            <Check size={14} /> Token saved
          </p>
        )}
      </section>

      <section style={cardStyle} aria-label="About">
        <h2 style={cardTitle}>About</h2>
        <p style={{ margin: 0, fontSize: 'var(--ms-font-size-sm)' }}>MediaServo Admin Dashboard v0.1.0</p>
        <p style={descStyle}>Remote control scenario — monitor device streams, consumers, audio conference rooms, and vehicle status.</p>
      </section>

      {clearOpen && (
        <Confirm
          open
          title="Clear the saved token?"
          message="The local copy is invalidated; you return to the login page on the next guarded visit."
          confirmLabel="Clear"
          tone="danger"
          onConfirm={handleClear}
          onCancel={() => setClearOpen(false)}
        />
      )}

    </section>
  );
}