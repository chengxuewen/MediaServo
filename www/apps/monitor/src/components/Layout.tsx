import { useEffect, useState } from 'react';
import { Outlet, useNavigate } from 'react-router-dom';
import { MonitorCog } from 'lucide-react';
import { useAuth } from '../hooks/useAuth';
import { logout } from '@mediaservo/client';
import './Layout.css';

/** Thin-shell topbar: brand + identity + logout. Cookie session (no browser token). */
export default function Layout() {
  const { role, username, authenticated } = useAuth();
  const [version, setVersion] = useState<string>('');
  const navigate = useNavigate();

  useEffect(() => {
    let alive = true;
    fetch('/health', { credentials: 'same-origin' })
      .then((r) => (r.ok ? r.json() : null))
      .then((h: { version?: string } | null) => { if (alive && h?.version) setVersion(h.version); })
      .catch(() => { /* version stays hidden when unavailable */ });
    return () => { alive = false; };
  }, []);

  const handleLogout = async () => {
    const result = await logout();
    if (result === 'local') navigate('/login');
  };

  return (
    <div className="monitor-shell">
      <header className="header">
        <span className="logo">
          <span className="logo-mark" aria-hidden="true"><MonitorCog size={16} /></span>
          MediaServo Monitor
        </span>
        <div className="header-right">
          <span className="version">
            {username ? `${username}${role ? ` [${role}]` : ''}` : ''}{version ? ` · v${version}` : ''}
          </span>
          {authenticated && (
            <button className="logout-btn" onClick={handleLogout}>Sign out</button>
          )}
        </div>
      </header>
      <main className="monitor-content">
        <Outlet />
      </main>
    </div>
  );
}
