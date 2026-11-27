import { useEffect, useState } from 'react';
import { useNavigate } from 'react-router-dom';
import { FloorBoard } from '@mediaservo/talk-ui';
import { listManagedRooms } from '../api/client';
import Rooms from './Rooms';
import Evidence from './Evidence';

/** One row of `GET /api/admin/floor` (intercom-board plan §4 W1). */
interface FloorRow {
  room_id: string;
  name: string | null;
  mode: string | null;
  state: 'held' | 'queued' | 'idle' | string;
  roster_count?: number;
  queue?: unknown[];
  grants?: string[];
}

/**
 * Intercom board page (talk-app T5 → intercom-board W3): one row per talk
 * room, six columns as the prototype renders them (name+id | mode | state |
 * timer | queue | actions). A down connection renders UNKNOWN, never idle.
 *
 * Room list: `GET /api/admin/floor` (read-only aggregate; it does NOT join a
 * room, so `roster_count` stays honest). Falls back to the managed-rooms list
 * when the aggregate is unavailable (older server), and then the board shows
 * ids with an unknown state rather than pretending everything is idle.
 */
export default function Intercom() {
  const navigate = useNavigate();
  const [tab, setTab] = useState<'board' | 'rooms' | 'evidence'>('board');
  const [rooms, setRooms] = useState<string[] | null>(null);
  const [names, setNames] = useState<Record<string, string>>({});
  const [inRoom, setInRoom] = useState<Record<string, number>>({});
  const [server, setServer] = useState<
    Record<string, { state?: string; mode?: string | null; grants?: string[]; queue?: unknown[] }>
  >({});
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let alive = true;

    const fallback = () =>
      listManagedRooms().then((r) => {
        if (!alive) return;
        setRooms(r.rooms.filter((x) => x.kind === 'talk').map((x) => x.id));
      });

    fetch('/api/admin/floor', {
      headers: { Authorization: `Bearer ${localStorage.getItem('mediaservo_admin_token') || ''}` },
    })
      .then((res) => (res.ok ? res.json() : Promise.reject(new Error(`HTTP ${res.status}`))))
      .then((body: { rooms?: FloorRow[]; floor_enabled?: boolean }) => {
        if (!alive) return;
        const rows = body.rooms ?? [];
        if (!rows.length) {
          // floor disabled or nothing seeded: keep the managed-rooms list as the
          // name source, but say so instead of showing an empty board.
          return fallback();
        }
        setRooms(rows.map((r) => r.room_id));
        setNames(Object.fromEntries(rows.filter((r) => r.name).map((r) => [r.room_id, r.name as string])));
        setInRoom(Object.fromEntries(rows.map((r) => [r.room_id, r.roster_count ?? 0])));
        setServer(
          Object.fromEntries(
            rows.map((r) => [
              r.room_id,
              { state: r.state, mode: r.mode, grants: r.grants ?? [], queue: r.queue ?? [] },
            ]),
          ),
        );
      })
      .catch(() => fallback())
      .catch((e: unknown) => {
        if (alive) setError(e instanceof Error ? e.message : String(e));
      });

    return () => {
      alive = false;
    };
  }, []);

  return (
    <section>
      <h1 style={{ margin: 0 }}>Intercom</h1>
      <p
        role="note"
        style={{
          color: 'var(--ms-color-text-muted)',
          fontSize: 'var(--ms-font-size-sm)',
          margin: 'var(--ms-space-1) 0 var(--ms-space-3)',
        }}
      >
        Floor control across groups
      </p>
      {error && <p role="alert">Failed to load the room list: {error}</p>}
      {rooms === null && !error && <p role="status">Loading rooms...</p>}
      <div className="hub-tabs" role="tablist" aria-label="Intercom">
        {(['board', 'rooms', 'evidence'] as const).map((t) => (
          <button
            key={t}
            role="tab"
            aria-selected={tab === t}
            className={tab === t ? 'hub-tab active' : 'hub-tab'}
            onClick={() => setTab(t)}
          >
            {t === 'board' ? 'Board' : t === 'rooms' ? 'Rooms' : 'Evidence'}
          </button>
        ))}
      </div>
      {tab === 'rooms' && <Rooms />}
      {tab === 'evidence' && <Evidence />}
      {tab === 'board' && rooms !== null && !error && (
        <FloorBoard
          rooms={rooms}
          names={names}
          inRoom={inRoom}
          server={server}
          onOpenRoom={(id) => navigate(`/intercom/${id}`)}
        />
      )}
    </section>
  );
}