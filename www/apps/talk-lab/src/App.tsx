import { useCallback, useEffect, useState } from 'react';
import { ChannelSession } from '@mediaservo/talk-ui';
import { clearToken, getToken } from '@mediaservo/client';
import Login from './pages/Login';

/**
 * Talk lab (intercom-board V59 §14.3) — the cross-host intercom client.
 *
 * What it is: a thin shell around the SHIPPED channel page. It adds exactly
 * three things the admin page cannot offer: a login that works on its own
 * origin, `?fake=1` synthetic audio (so a machine without a mic can hold the
 * floor), and `?room=` so a link can drop straight into a room.
 *
 * What it is not: a second intercom implementation. Every surface inside a room
 * is `ChannelSession` from @mediaservo/talk-ui — the same component the admin
 * console renders, so the lab can never drift from the product UI.
 *
 * Multi-peer = multiple tabs/machines: one page is one member, by construction.
 */

interface FloorRow {
  room_id: string;
  name: string | null;
  mode: string | null;
  state: string;
  roster_count?: number;
}

/** `?room=` is a plain query param: the app has no router on purpose. */
const ROOM_FROM_URL = new URLSearchParams(window.location.search).get('room') ?? '';

export default function App() {
  const [token, setToken] = useState<string | null>(() => getToken());
  const [rooms, setRooms] = useState<FloorRow[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [room, setRoom] = useState<string>(ROOM_FROM_URL);

  const load = useCallback(async (tok: string) => {
    try {
      const res = await fetch('/api/admin/floor', {
        headers: { Authorization: `Bearer ${tok}` },
      });
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      const body = (await res.json()) as { rooms?: FloorRow[] };
      setRooms(body.rooms ?? []);
      setError(null);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  }, []);

  useEffect(() => {
    if (token) void load(token);
  }, [token, load]);

  if (!token) return <Login onDone={() => setToken(getToken())} />;

  if (room) {
    return (
      <main style={{ padding: 'var(--ms-space-4)', background: 'var(--ms-color-bg)', minHeight: '100vh' }}>
        <ChannelSession roomId={room} onBack={() => setRoom('')} />
      </main>
    );
  }

  return (
    <main style={{ padding: 'var(--ms-space-4)', background: 'var(--ms-color-bg)', minHeight: '100vh', color: 'var(--ms-color-text)' }}>
      <header style={{ display: 'flex', alignItems: 'baseline', gap: 'var(--ms-space-3)', marginBottom: 'var(--ms-space-3)' }}>
        <h1 style={{ fontSize: 'var(--ms-font-size-md)', fontWeight: 600, margin: 0 }}>Talk lab</h1>
        <span style={{ fontSize: 'var(--ms-font-size-xs)', color: 'var(--ms-color-text-tertiary)' }}>
          one page = one member · open this URL on another machine (or tab) for a second member · add
          <code> ?fake=1 </code> for synthetic audio
        </span>
        <span style={{ marginLeft: 'auto', display: 'flex', gap: 'var(--ms-space-2)' }}>
          <button type="button" onClick={() => void load(token)}>Refresh</button>
          <button type="button" onClick={() => { clearToken(); setToken(null); setRoom(''); }}>Sign out</button>
        </span>
      </header>

      {error && (
        <p role="alert" style={{ color: 'var(--ms-color-danger)', fontSize: 'var(--ms-font-size-sm)' }}>
          {error} — the lab needs the floor aggregate (`GET /api/admin/floor`); an operator account may be required.
        </p>
      )}

      {!rooms && !error && <p style={{ fontSize: 'var(--ms-font-size-sm)' }}>Loading rooms…</p>}

      {rooms && (
        <table style={{ borderCollapse: 'collapse', fontSize: 'var(--ms-font-size-sm)', width: '100%', maxWidth: 720 }}>
          <thead>
            <tr style={{ textAlign: 'left', color: 'var(--ms-color-text-tertiary)' }}>
              <th style={{ padding: '6px 8px' }}>room</th>
              <th style={{ padding: '6px 8px' }}>mode</th>
              <th style={{ padding: '6px 8px' }}>state</th>
              <th style={{ padding: '6px 8px' }}>in room</th>
              <th style={{ padding: '6px 8px' }} />
            </tr>
          </thead>
          <tbody>
            {rooms.map((r) => (
              <tr key={r.room_id} style={{ borderTop: '1px solid var(--ms-color-border)' }}>
                <td style={{ padding: '6px 8px' }}>{r.name ?? r.room_id}</td>
                <td style={{ padding: '6px 8px' }}>{r.mode ?? '—'}</td>
                <td style={{ padding: '6px 8px' }}>{r.state}</td>
                <td style={{ padding: '6px 8px' }}>{r.roster_count ?? 0}</td>
                <td style={{ padding: '6px 8px' }}>
                  <button type="button" onClick={() => setRoom(r.room_id)}>Join</button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}

      {rooms?.length === 0 && (
        <p style={{ fontSize: 'var(--ms-font-size-sm)', color: 'var(--ms-color-text-muted)' }}>
          No designated talk rooms — seed them with MEDIASERVO_FLOOR_ROOMS on the server.
        </p>
      )}
    </main>
  );
}