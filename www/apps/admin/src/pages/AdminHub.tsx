import { useEffect, useState } from 'react';
import type { ReactNode } from 'react';
import { useLocation, useNavigate } from 'react-router-dom';
import Vehicles from './Vehicles';
import Settings from './Settings';
import Bundles from './Bundles';
import { useAuth } from '../hooks/useAuth';

/**
 * Admin hub (UI-1 B'): overview + low-frequency entries only. High-frequency
 * management pages live directly in the sidebar Administration group.
 */
const TABS: { id: string; label: string; el: ReactNode; adminOnly?: boolean; monitor?: boolean }[] = [
  { id: 'fleet', label: 'Fleet', el: <Vehicles />, monitor: true },
  { id: 'bundles', label: 'Bundles', el: <Bundles />, monitor: true },
  { id: 'settings', label: 'Settings', el: <Settings /> },
];

export default function AdminHub() {
  const { isAdmin, canMonitor } = useAuth();
  const navigate = useNavigate();
  const location = useLocation();
  const visible = TABS.filter((t) => (t.adminOnly ? isAdmin : t.monitor ? canMonitor : true));
  const state = location.state as { tab?: string; query?: string } | null;
  const requested = state?.tab;
  const initial = visible.some((t) => t.id === requested) ? requested! : visible[0]?.id ?? 'settings';
  const [tab, setTab] = useState(initial);

  useEffect(() => {
    const t = (location.state as { tab?: string } | null)?.tab;
    if (t && visible.some((v) => v.id === t)) setTab(t);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [location.state]);

  const active = visible.find((t) => t.id === tab) ?? visible[0];

  return (
    <section>
      <h1 style={{ margin: '0 0 var(--ms-space-2)' }}>Admin hub</h1>
      <p role="note" style={{ color: 'var(--ms-color-text-tertiary)', fontSize: 'var(--ms-font-size-xs)', margin: '0 0 var(--ms-space-3)' }}>
        Low-frequency entries. High-frequency management lives in the Administration navigation group.
      </p>
      <div className="hub-tabs" role="tablist" aria-label="Administration">
        {visible.map((t) => (
          <button
            key={t.id}
            role="tab"
            aria-selected={t.id === active?.id}
            className={t.id === active?.id ? 'hub-tab active' : 'hub-tab'}
            onClick={() => setTab(t.id)}
          >
            {t.label}
          </button>
        ))}
      </div>
      <div role="tabpanel">
        {active?.el}
      </div>
      {isAdmin && (
        <div style={{ marginTop: 'var(--ms-space-4)' }}>
          <h2 style={{ fontSize: 'var(--ms-font-size-sm)', fontWeight: 'var(--ms-font-weight-semibold)', margin: '0 0 var(--ms-space-2)' }}>Quick links</h2>
          <div style={{ display: 'flex', gap: 'var(--ms-space-2)', flexWrap: 'wrap' }}>
            <button className="nav-item" style={{ border: '1px solid var(--ms-color-border)', borderRadius: 'var(--ms-radius-md)' }} onClick={() => navigate('/devices')}>Devices</button>
            <button className="nav-item" style={{ border: '1px solid var(--ms-color-border)', borderRadius: 'var(--ms-radius-md)' }} onClick={() => navigate('/accounts')}>Accounts</button>
            <button className="nav-item" style={{ border: '1px solid var(--ms-color-border)', borderRadius: 'var(--ms-radius-md)' }} onClick={() => navigate('/access')}>Access</button>
            <button className="nav-item" style={{ border: '1px solid var(--ms-color-border)', borderRadius: 'var(--ms-radius-md)' }} onClick={() => navigate('/audit')}>Audit</button>
          </div>
        </div>
      )}
      <div style={{ marginTop: 'var(--ms-space-4)' }}>
        <h2 style={{ fontSize: 'var(--ms-font-size-sm)', fontWeight: 'var(--ms-font-weight-semibold)', margin: '0 0 var(--ms-space-2)' }}>Planned / not enabled</h2>
        <p role="note" style={{ color: 'var(--ms-color-text-muted)', fontSize: 'var(--ms-font-size-sm)', margin: 0 }}>
          Recording, Meeting and Remote control surfaces are planned and not enabled in this build.
        </p>
      </div>
    </section>
  );
}
