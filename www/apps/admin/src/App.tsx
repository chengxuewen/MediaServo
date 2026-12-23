import { useEffect, useState, type ReactNode } from 'react';
import { Routes, Route, Navigate, useLocation } from 'react-router-dom';
import Layout from './components/Layout';
import Login from './pages/Login';
import Dashboard from './pages/Dashboard';
import Settings from './pages/Settings';
import Vehicles from './pages/Vehicles';
import Devices from './pages/Devices';
import Accounts from './pages/Accounts';
import Access from './pages/Access';
import Audit from './pages/Audit';
import Intercom from './pages/Intercom';
import IntercomSession from './pages/IntercomSession';
import Rooms from './pages/Rooms';
import AdminHub from './pages/AdminHub';
import Evidence from './pages/Evidence';
import Bundles from './pages/Bundles';
// A (shell-stays): monitor realtime face as an in-shell SPA route (shared source).
import MonitorPage from '@monitor/pages/Home';
import { FloorNotifProvider } from './notifications';
import { refreshSession } from './api/client';
import { useAuth } from './hooks/useAuth';

/** Boot gate: restore cookie session once via /api/auth/session (no localStorage token). */
function AuthGate({ children }: { children: ReactNode }) {
  const [state, setState] = useState<'loading' | 'ready' | 'error'>('loading');
  const [error, setError] = useState<string>('');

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
        {error || 'Sign-in service is unavailable.'}{' '}
        <button type="button" onClick={boot} style={{ marginLeft: 'var(--ms-space-2)' }}>Retry</button>
      </div>
    );
  }
  return <>{children}</>;
}

/** Route guard — redirect to /login when no session (login page is public). */
function RequireAuth({ children }: { children: ReactNode }) {
  const { authenticated } = useAuth();
  const location = useLocation();
  if (!authenticated) {
    const returnTo = encodeURIComponent(location.pathname + location.search);
    return <Navigate to={`/login?returnTo=${returnTo}`} replace />;
  }
  return <>{children}</>;
}

/** Route guard — non-admin hitting device/account management is redirected to / with a notice. */
function RequireAdmin({ children }: { children: ReactNode }) {
  const { isAdmin } = useAuth();
  if (!isAdmin) return <Navigate to="/" replace state={{ notice: 'Admin access required' }} />;
  return <>{children}</>;
}

/**
 * V60 (O1=B): the nav hides Intercom from operators (canMonitor), so the route
 * must not be a hidden entrance — typing the URL sends them home with a notice.
 */
function RequireDispatch({ children }: { children: ReactNode }) {
  const { canMonitor } = useAuth();
  if (!canMonitor) return <Navigate to="/" replace state={{ notice: 'Dispatch access required' }} />;
  return <>{children}</>;
}

export default function App() {
  return (
    <FloorNotifProvider>
      <AuthGate>
        <Routes>
          <Route path="/login" element={<Login />} />
          <Route element={<RequireAuth><Layout /></RequireAuth>}>
            <Route path="/" element={<Dashboard />} />
            <Route path="/devices" element={<RequireAdmin><Devices /></RequireAdmin>} />
            <Route path="/accounts" element={<RequireAdmin><Accounts /></RequireAdmin>} />
            <Route path="/access" element={<RequireAdmin><Access /></RequireAdmin>} />
            <Route path="/audit" element={<RequireAdmin><Audit /></RequireAdmin>} />
            <Route path="/apikeys" element={<Navigate to="/access?tab=keys" replace />} />
            <Route path="/audio" element={<Navigate to="/intercom" replace />} />
            <Route path="/monitor" element={<MonitorPage />} />
            <Route path="/intercom" element={<RequireDispatch><Intercom /></RequireDispatch>} />
            <Route path="/intercom/:roomId" element={<RequireDispatch><IntercomSession /></RequireDispatch>} />
            <Route path="/rooms" element={<Rooms />} />
            <Route path="/admin" element={<AdminHub />} />
            <Route path="/evidence" element={<Evidence />} />
            <Route path="/bundles" element={<RequireDispatch><Bundles /></RequireDispatch>} />
            <Route path="/vehicles" element={<Vehicles />} />
            <Route path="/settings" element={<Settings />} />
          </Route>
        </Routes>
      </AuthGate>
    </FloorNotifProvider>
  );
}
