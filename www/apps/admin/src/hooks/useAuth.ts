import { useEffect, useState } from 'react';
import { getSession, subscribeAuth, type AuthSession } from '../api/client';

/** M6: cookie-session auth state (in-memory CSRF; restored via /api/auth/session). */
export function useAuth() {
  const [session, setSession] = useState<AuthSession | null>(() => getSession());

  useEffect(() => {
    return subscribeAuth(() => setSession(getSession()));
  }, []);

  const role = session?.role ?? null;
  const username = session?.username ?? null;
  const isAdmin = role === 'admin';
  const isDispatcher = role === 'dispatcher';
  const authenticated = session !== null;
  // Admin REST admits admin|dispatcher (server auth_middleware); operator/viewer
  // land on Settings/profile only (mirrors server truth, I1 review fix).
  const canMonitor = isAdmin || isDispatcher;

  return { session, authenticated, role, username, isAdmin, isDispatcher, canMonitor };
}
