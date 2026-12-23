import { Routes, Route, Navigate } from 'react-router-dom';
import { useEffect, useState, type ReactNode } from 'react';
import Layout from './components/Layout';
import Login from './pages/Login';
import Home from './pages/Home';
import { useAuth } from './hooks/useAuth';
import { refreshSession } from '@mediaservo/client';

function AuthGate({ children }: { children: ReactNode }) {
  const [state, setState] = useState<'loading' | 'ready' | 'error'>('loading');
  const [error, setError] = useState('');
  const boot = () => {
    setState('loading');
    refreshSession()
      .then(() => setState('ready'))
      .catch((e) => {
        setError(e instanceof Error ? e.message : 'Session check failed');
        setState('error');
      });
  };
  useEffect(() => { boot(); }, []);
  if (state === 'loading') {
    return <div role="status" style={{ padding: 'var(--ms-space-6)', color: 'var(--ms-color-text-secondary)' }}>Checking session…</div>;
  }
  if (state === 'error') {
    return (
      <div role="alert" style={{ padding: 'var(--ms-space-6)', color: 'var(--ms-color-danger)' }}>
        {error || 'Sign-in service is unavailable.'} <button type="button" onClick={boot}>Retry</button>
      </div>
    );
  }
  return <>{children}</>;
}

function RequireAuth({ children }: { children: ReactNode }) {
  const { authenticated } = useAuth();
  if (!authenticated) return <Navigate to="/login" replace />;
  return <>{children}</>;
}

export default function App() {
  return (
    <AuthGate>
      <Routes>
        <Route path="/login" element={<Login />} />
        <Route element={<RequireAuth><Layout /></RequireAuth>}>
          <Route path="/" element={<Home />} />
          <Route path="*" element={<Navigate to="/" replace />} />
        </Route>
      </Routes>
    </AuthGate>
  );
}
