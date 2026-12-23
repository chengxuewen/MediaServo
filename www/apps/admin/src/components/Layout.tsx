import { useEffect, useState } from 'react';
import { NavLink, Outlet, useNavigate, useLocation } from 'react-router-dom';
import { useAuth } from '../hooks/useAuth';
import { logout } from '../api/client';
import { FloorNotifChips, useFloorNotifs } from '../notifications';
import './Layout.css';
import {
  Radio,
  LayoutDashboard,
  MonitorCog,
  Users,
  Sliders,
  FileAudio,
  FileArchive,
  ShieldCheck,
  ScrollText,
  KeyRound,
} from 'lucide-react';

const PAGE_LABELS: Record<string, string> = {
  '': 'Overview',
  monitor: 'Monitor Center',
  intercom: 'Intercom',
  admin: 'Admin hub',
  settings: 'Settings',
  devices: 'Devices',
  rooms: 'Rooms',
  accounts: 'Accounts',
  access: 'Access',
  audit: 'Audit',
  apikeys: 'Keys',
  evidence: 'Evidence',
  bundles: 'Bundles',
  vehicles: 'Fleet',
};

function labelFor(pathname: string): string {
  const p = pathname.replace(/\/+$/, '').split('/').pop() || '';
  return PAGE_LABELS[p] ?? (p ? p.replace(/-/g, ' ').replace(/\b\w/g, (c) => c.toUpperCase()) : 'Overview');
}

export default function Layout() {
  const { role, username, canMonitor, isAdmin, authenticated } = useAuth();
  const { heldCount } = useFloorNotifs();
  const navigate = useNavigate();
  const location = useLocation();
  const notices = (location.state as { notice?: string } | null)?.notice;
  const pageLabel = labelFor(location.pathname);
  const [version, setVersion] = useState<string>('');

  useEffect(() => { document.title = `${pageLabel} · MediaServo`; }, [pageLabel]);

  useEffect(() => {
    let alive = true;
    fetch('/health', { credentials: 'same-origin' })
      .then((r) => (r.ok ? r.json() : null))
      .then((h: { version?: string } | null) => { if (alive && h?.version) setVersion(h.version); })
      .catch(() => { /* version stays hidden when unavailable */ });
    return () => { alive = false; };
  }, []);

  // V21 desktop sidebar collapse -> 58px icon rail; narrow viewports use a drawer.
  const [navCollapsed, setNavCollapsed] = useState(() => {
    try { return localStorage.getItem('msrv_nav_collapsed') === '1'; } catch { return false; }
  });
  const [narrow, setNarrow] = useState(() => window.matchMedia('(max-width: 900px)').matches);
  const [drawerOpen, setDrawerOpen] = useState(false);
  useEffect(() => {
    const mq = window.matchMedia('(max-width: 900px)');
    const on = () => { setNarrow(mq.matches); if (!mq.matches) setDrawerOpen(false); };
    mq.addEventListener('change', on);
    return () => mq.removeEventListener('change', on);
  }, []);
  useEffect(() => { try { localStorage.setItem('msrv_nav_collapsed', navCollapsed ? '1' : '0'); } catch { /* silent */ } }, [navCollapsed]);
  useEffect(() => { setDrawerOpen(false); }, [location.pathname]);
  const navMin = !narrow && navCollapsed;

  const inAdminSection = ['/devices', '/accounts', '/access', '/audit', '/admin', '/settings', '/apikeys'].some(
    (p) => location.pathname === p || location.pathname.startsWith(`${p}/`),
  );
  const [adminOpen, setAdminOpen] = useState(true);
  useEffect(() => { if (inAdminSection) setAdminOpen(true); }, [inAdminSection]);

  // T8 weaknet panel entry card: probe once per mount (HEAD /weaknet/v1/capabilities), no polling.
  const [wnet, setWnet] = useState<'ok' | 'no-proxy' | 'down' | null>(null);
  const showWnet = isAdmin && window.location.port !== '5173';
  useEffect(() => {
    if (!showWnet) return;
    let ignore = false;
    fetch('/weaknet/v1/capabilities', { method: 'HEAD' })
      .then((r) => {
        if (ignore) return;
        const ct = r.headers.get('content-type') || '';
        setWnet(r.ok ? (ct.includes('json') ? 'ok' : 'no-proxy') : r.status >= 500 ? 'down' : 'ok');
      })
      .catch(() => { if (!ignore) setWnet('down'); });
    return () => { ignore = true; };
  }, [showWnet]);

  const handleLogout = async () => {
    const result = await logout();
    if (result === 'local') navigate('/login');
  };

  const [userMenu, setUserMenu] = useState(false);
  useEffect(() => {
    if (!userMenu) return;
    const onKey = (e: KeyboardEvent) => { if (e.key === 'Escape') setUserMenu(false); };
    const onClick = (e: MouseEvent) => { if (!(e.target as HTMLElement).closest('.user-wrap')) setUserMenu(false); };
    window.addEventListener('keydown', onKey);
    window.addEventListener('mousedown', onClick);
    return () => { window.removeEventListener('keydown', onKey); window.removeEventListener('mousedown', onClick); };
  }, [userMenu]);

  const initials = (username ?? 'user').slice(0, 2).toUpperCase();
  const navClass = ({ isActive }: { isActive: boolean }) => (isActive ? 'nav-item active' : 'nav-item');

  return (
    <div className="layout">
      {notices && <div className="notice-banner">ℹ️ {notices}</div>}
      <header className="header">
        <div className="header-left">
          {narrow && (
            <button
              className="nav-drawer-toggle"
              aria-label={drawerOpen ? 'Close navigation' : 'Open navigation'}
              aria-expanded={drawerOpen}
              onClick={() => setDrawerOpen((o) => !o)}
            >
              ☰
            </button>
          )}
          <span className="logo"><span className="logo-mark" aria-hidden="true"><Radio size={16} /></span><span className="logo-text">MediaServo</span></span>
          <span className="header-rule" aria-hidden="true" />
          <span className="header-page" aria-current="page">{pageLabel}</span>
        </div>
        <div className="header-right">
          <FloorNotifChips />
          <span className="version visually-hidden">{username ? `${username}${role ? ` [${role}]` : ''} · ` : ''}{version ? `v${version}` : ''}</span>
          {authenticated && (
            <div className="user-wrap">
              <button
                className="user-chip"
                aria-haspopup="menu"
                aria-expanded={userMenu}
                aria-label="User menu"
                onClick={() => setUserMenu((o) => !o)}
              >
                <span className="avatar" aria-hidden="true">{initials}</span>
                <span className="user-name">{username ?? 'user'}</span>
                <span className="caret" aria-hidden="true">▾</span>
              </button>
              {userMenu && (
                <div className="user-menu" role="menu">
                  <div className="um-head">{username}{role ? ` · ${role}` : ''}{version ? ` · v${version}` : ''}</div>
                  {canMonitor && (
                    <button role="menuitem" className="um-item" onClick={() => { setUserMenu(false); navigate('/admin'); }}>
                      Admin hub
                    </button>
                  )}
                  <button role="menuitem" className="um-item" onClick={() => { setUserMenu(false); navigate('/settings'); }}>
                    Settings
                  </button>
                  <button role="menuitem" className="um-item logout-btn" onClick={handleLogout}>Sign out</button>
                </div>
              )}
            </div>
          )}
        </div>
      </header>
      <div className={`main${navMin ? ' nav-min' : ''}${drawerOpen ? ' nav-open' : ''}`}>
        {narrow && drawerOpen && <div className="nav-scrim" onClick={() => setDrawerOpen(false)} aria-hidden="true" />}
        <nav className="sidebar" aria-label="primary">
          <div className="nav-head">
            <span className="nav-title">Navigation</span>
            {!narrow && (
              <button
                className="nav-collapse"
                onClick={() => setNavCollapsed((c) => !c)}
                title={navMin ? 'Expand navigation' : 'Collapse navigation'}
                aria-label={navMin ? 'Expand navigation' : 'Collapse navigation'}
                aria-expanded={!navMin}
              >
                {navMin ? '›' : '‹'}
              </button>
            )}
          </div>
          <div className="nav-group">
            <span className="nav-group-label">Overview</span>
            <NavLink to="/" end title="Overview" className={navClass}>
              <LayoutDashboard size={15} /><span className="nav-label">Overview</span>
            </NavLink>
          </div>
          <div className="nav-group">
            <span className="nav-group-label">Surveillance</span>
            {canMonitor && (
              <>
                <NavLink to="/monitor" title="Monitor: realtime surveillance wall (in-shell)" className={navClass}>
                  <MonitorCog size={15} /><span className="nav-label">Monitor</span>
                </NavLink>
                <NavLink to="/bundles" title="Diagnostic bundles (read-only for dispatcher)" className={navClass}>
                  <FileArchive size={15} /><span className="nav-label">Bundles</span>
                </NavLink>
              </>
            )}
          </div>
          <div className="nav-group">
            <span className="nav-group-label">Communication</span>
            {canMonitor && (
              <NavLink to="/intercom" title="Intercom" className={navClass}>
                <Radio size={15} /><span className="nav-label">Intercom</span>
                {heldCount > 0 && <span className="nav-badge">{heldCount}</span>}
              </NavLink>
            )}
          </div>
          {isAdmin && (
            <div className="nav-group">
              <button
                className="nav-group-label nav-group-toggle"
                aria-expanded={adminOpen}
                onClick={() => setAdminOpen((o) => !o)}
              >
                Administration <span aria-hidden="true">{adminOpen ? '▾' : '▸'}</span>
              </button>
              {adminOpen && (
                <>
                  <NavLink to="/devices" title="Devices" className={navClass}>
                    <MonitorCog size={15} /><span className="nav-label">Devices</span>
                  </NavLink>
                  <NavLink to="/accounts" title="Accounts" className={navClass}>
                    <Users size={15} /><span className="nav-label">Accounts</span>
                  </NavLink>
                  <NavLink to="/access" title="Access: API keys, provider & SSO, break-glass" className={navClass}>
                    <KeyRound size={15} /><span className="nav-label">Access</span>
                  </NavLink>
                  <NavLink to="/audit" title="Audit" className={navClass}>
                    <ScrollText size={15} /><span className="nav-label">Audit</span>
                  </NavLink>
                  <NavLink to="/admin" title="Admin hub" className={navClass}>
                    <ShieldCheck size={15} /><span className="nav-label">Admin hub</span>
                  </NavLink>
                </>
              )}
            </div>
          )}
          {isAdmin && (
            <div className="nav-group">
              <span className="nav-group-label">Platform</span>
              <NavLink to="/vehicles" title="Fleet status" className={navClass}>
                <Sliders size={15} /><span className="nav-label">Fleet</span>
              </NavLink>
              <NavLink to="/rooms" title="Rooms" className={navClass}>
                <FileAudio size={15} /><span className="nav-label">Rooms</span>
              </NavLink>
              <NavLink to="/evidence" title="Evidence" className={navClass}>
                <FileAudio size={15} /><span className="nav-label">Evidence</span>
              </NavLink>
              {showWnet && (
                <a href="/weaknet/" target="_blank" rel="noopener noreferrer"
                   className={wnet ? 'nav-item dim' : 'nav-item'}
                   title={wnet === 'no-proxy' ? 'Reverse-proxy block missing (check Caddy)' : wnet === 'down' ? 'weaknet serve not running' : 'Weaknet Panel'}>
                  <Sliders size={15} /><span className="nav-label">Weaknet Panel</span>
                </a>
              )}
            </div>
          )}
          <div className="nav-foot"><span>{version ? `v${version}` : ''} · admin</span></div>
        </nav>
        <main className="content">
          <Outlet />
        </main>
      </div>
    </div>
  );
}
