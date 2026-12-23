import { useEffect, useState } from 'react';
import { getSession, subscribeAuth, type AuthSession } from '@mediaservo/client';

/** M6: cookie-session auth state (mirrors admin hook; reuses @mediaservo/client). */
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
  const canMonitor = isAdmin || isDispatcher;

  return { session, authenticated, role, username, isAdmin, isDispatcher, canMonitor };
}
