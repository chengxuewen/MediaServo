import { useState, type FormEvent } from 'react';
import { Button, Input } from '@mediaservo/react';
import { login, setToken } from '@mediaservo/client';

/**
 * Talk lab login. Deliberately its own card instead of a redirect to /login:
 * in dev the lab runs on :5177 and the admin login lives on :5173, and
 * localStorage is per-origin — a redirect would land on a route that does not
 * exist there. Same endpoint (`/api/auth/login`) and same token key as
 * admin/monitor, so a session started here is usable on /admin and back.
 */
export default function Login({ onDone }: { onDone: () => void }) {
  const [username, setUsername] = useState('');
  const [password, setPassword] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const submit = async (e: FormEvent) => {
    e.preventDefault();
    if (!username.trim() || !password) return;
    setBusy(true);
    setError(null);
    try {
      const resp = await login(username.trim(), password);
      setToken(resp.token);
      onDone();
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Login failed');
    } finally {
      setBusy(false);
    }
  };

  return (
    <main style={{ minHeight: '100vh', display: 'flex', alignItems: 'center', justifyContent: 'center', background: 'var(--ms-color-bg)' }}>
      <form
        onSubmit={submit}
        style={{
          width: 320,
          background: 'var(--ms-color-surface)',
          border: '1px solid var(--ms-color-border)',
          borderRadius: 'var(--ms-radius-md)',
          padding: 'var(--ms-space-6)',
          display: 'flex',
          flexDirection: 'column',
          gap: 'var(--ms-space-3)',
        }}
      >
        <h1 style={{ fontSize: 'var(--ms-font-size-md)', fontWeight: 600, textAlign: 'center', margin: 0 }}>
          Talk Lab
        </h1>
        <p role="note" style={{ fontSize: 'var(--ms-font-size-xs)', color: 'var(--ms-color-text-tertiary)', textAlign: 'center', margin: 0 }}>
          Sign in with a cockpit account. The lab joins rooms as a real intercom client.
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
        <Button variant="primary" type="submit" disabled={busy} disabledReason="Signing in…">
          {busy ? 'Signing in...' : 'Login'}
        </Button>
      </form>
    </main>
  );
}