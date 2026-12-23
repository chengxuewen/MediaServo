import { useCallback, useEffect, useState, type FormEvent } from 'react';
import { Navigate, useNavigate } from 'react-router-dom';
import { Button, Input } from '@mediaservo/react';
import {
  AuthRequestError,
  fetchCapabilities,
  hasSession,
  login,
  loginBreakGlass,
  oidcLoginUrl,
  type AuthCapabilities,
} from '@mediaservo/client';

/** M6 / UI-4: monitor login with the same three modes as admin (cookie session). */
export default function Login() {
  const navigate = useNavigate();
  const [caps, setCaps] = useState<AuthCapabilities | null>(null);
  const [capsError, setCapsError] = useState<string | null>(null);
  const [username, setUsername] = useState('');
  const [password, setPassword] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [loggingIn, setLoggingIn] = useState(false);
  const [bgOpen, setBgOpen] = useState(false);
  const [bgUsername, setBgUsername] = useState('');
  const [bgReason, setBgReason] = useState('');
  const [bgSecret, setBgSecret] = useState('');
  const [bgError, setBgError] = useState<string | null>(null);
  const [bgBusy, setBgBusy] = useState(false);

  const loadCaps = useCallback(() => {
    setCapsError(null);
    fetchCapabilities()
      .then((c) => setCaps(c))
      .catch(() => setCapsError('Sign-in status is unavailable — try again or use break-glass.'));
  }, []);

  useEffect(() => { loadCaps(); }, [loadCaps]);

  if (hasSession()) return <Navigate to="/" replace />;

  const handleSubmit = async (e: FormEvent) => {
    e.preventDefault();
    if (!username.trim() || !password || loggingIn) return;
    setLoggingIn(true);
    setError(null);
    try {
      await login(username.trim(), password);
      navigate('/', { replace: true });
    } catch (err) {
      setError(err instanceof AuthRequestError ? err.message : 'Sign in failed — try again.');
    } finally {
      setLoggingIn(false);
    }
  };

  const handleBreakGlass = async (e: FormEvent) => {
    e.preventDefault();
    if (!bgUsername.trim() || !bgReason.trim() || !bgSecret || bgBusy) return;
    setBgBusy(true);
    setBgError(null);
    try {
      await loginBreakGlass(bgUsername.trim(), bgReason.trim(), bgSecret);
      navigate('/', { replace: true });
    } catch (err) {
      setBgError(err instanceof AuthRequestError ? err.message : 'Break-glass sign-in failed.');
    } finally {
      setBgBusy(false);
    }
  };

  const isOidc = caps?.auth_mode === 'oidc';

  return (
    <div style={{ minHeight: '100vh', display: 'flex', alignItems: 'center', justifyContent: 'center', background: 'var(--ms-color-bg)', padding: 'var(--ms-space-4)' }}>
      <div style={{ width: 360, display: 'flex', flexDirection: 'column', gap: 'var(--ms-space-3)' }}>
        <form
          onSubmit={handleSubmit}
          style={{
            background: 'var(--ms-color-surface)',
            border: '1px solid var(--ms-color-border)',
            borderRadius: 'var(--ms-radius-md)',
            padding: 'var(--ms-space-6)',
            boxShadow: 'var(--ms-shadow-1)',
            display: 'flex',
            flexDirection: 'column',
            gap: 'var(--ms-space-3)',
          }}
        >
          <h1 style={{ fontSize: 'var(--ms-font-size-md)', fontWeight: 'var(--ms-font-weight-semibold)', textAlign: 'center', margin: 0 }}>
            Monitor Login
          </h1>
          {capsError && (
            <p role="alert" style={{ fontSize: 'var(--ms-font-size-xs)', color: 'var(--ms-color-danger)', margin: 0 }}>
              {capsError} <button type="button" onClick={loadCaps} style={{ textDecoration: 'underline' }}>Retry</button>
            </p>
          )}
          {isOidc ? (
            <>
              <p role="note" style={{ fontSize: 'var(--ms-font-size-xs)', color: 'var(--ms-color-text-tertiary)', textAlign: 'center', margin: 0 }}>
                Sign in through your organization&apos;s identity provider.
              </p>
              <Button variant="primary" type="button" onClick={() => window.location.assign(oidcLoginUrl())}>
                Sign in with SSO
              </Button>
            </>
          ) : (
            <>
              <p role="note" style={{ fontSize: 'var(--ms-font-size-xs)', color: 'var(--ms-color-text-tertiary)', textAlign: 'center', margin: 0 }}>
                Sign in with a cockpit account. The realtime wall requires admin / dispatcher.
              </p>
              <Input
                type="text"
                placeholder="username"
                aria-label="Username"
                value={username}
                onChange={(e) => setUsername(e.target.value)}
                autoComplete="username"
                autoFocus
              />
              <Input
                type="password"
                placeholder="password"
                aria-label="Password"
                value={password}
                onChange={(e) => setPassword(e.target.value)}
                autoComplete="current-password"
              />
              {error && (
                <p role="alert" style={{ color: 'var(--ms-color-danger)', fontSize: 'var(--ms-font-size-sm)', margin: 0 }}>
                  {error}
                </p>
              )}
              <Button variant="primary" type="submit" disabled={loggingIn} disabledReason="Signing in…">
                {loggingIn ? 'Signing in...' : 'Login'}
              </Button>
            </>
          )}
        </form>
        <div style={{ textAlign: 'center' }}>
          <button
            type="button"
            onClick={() => setBgOpen((o) => !o)}
            aria-expanded={bgOpen}
            style={{ background: 'none', border: 'none', color: 'var(--ms-color-text-tertiary)', fontSize: 'var(--ms-font-size-xs)', textDecoration: 'underline', cursor: 'pointer' }}
          >
            Break-glass emergency sign-in
          </button>
        </div>
        {bgOpen && (
          <form
            onSubmit={handleBreakGlass}
            aria-label="Break-glass emergency sign-in"
            style={{
              background: 'var(--ms-color-surface)',
              border: '1px solid var(--ms-color-warning)',
              borderRadius: 'var(--ms-radius-md)',
              padding: 'var(--ms-space-4)',
              display: 'flex',
              flexDirection: 'column',
              gap: 'var(--ms-space-2)',
            }}
          >
            <Input label="Emergency username" id="bg-username" value={bgUsername} onChange={(e) => setBgUsername(e.target.value)} />
            <Input label="Reason" id="bg-reason" value={bgReason} onChange={(e) => setBgReason(e.target.value)} placeholder="Provider outage INC-1234" />
            <Input label="One-time credential" id="bg-secret" type="password" value={bgSecret} onChange={(e) => setBgSecret(e.target.value)} autoComplete="off" />
            {bgError && <p role="alert" style={{ color: 'var(--ms-color-danger)', fontSize: 'var(--ms-font-size-sm)', margin: 0 }}>{bgError}</p>}
            <Button variant="primary" type="submit" disabled={bgBusy} disabledReason="Signing in…">
              {bgBusy ? 'Signing in...' : 'Break-glass sign in'}
            </Button>
          </form>
        )}
      </div>
    </div>
  );
}
