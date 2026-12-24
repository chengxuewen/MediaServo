import { useCallback, useEffect, useState } from 'react';
import { useNavigate } from 'react-router-dom';
import { FloorBoard } from '@mediaservo/talk-ui';
import { forceReleaseFloor, getFloorIndex, listManagedRooms } from '../api/client';
import { getRole } from '@mediaservo/client';
import Rooms from './Rooms';
import Evidence from './Evidence';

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
  // WS floor mutations are asynchronous: let the command reach the server before
  // re-reading the aggregate so the row does not stay on the previous state.
  const FLOOR_MUTATION_SETTLE_MS = 250;
  /** Prototype footer `Auto-refresh`: default OFF, 5 s aggregate re-read. */
  const [autoRefresh, setAutoRefresh] = useState(false);

  // The aggregate is the board's only state source (V59 A2). It is re-read on
  // mount, on demand (Auto-refresh), and after a mutation; the per-room WS stays
  // a command channel + liveness signal, never a display source.
  const loadFloor = useCallback(async () => {
    try {
      const body = await getFloorIndex();
      const rows = body.rooms ?? [];
      if (!rows.length) {
        // floor disabled or nothing seeded: keep the managed-rooms list as the
        // name source, but say so instead of showing an empty board.
        const r = await listManagedRooms();
        setRooms(r.rooms.filter((x) => x.kind === 'talk').map((x) => x.id));
        return;
      }
      setRooms(rows.map((r) => r.room_id));
      setNames(Object.fromEntries(rows.filter((r) => r.name).map((r) => [r.room_id, r.name as string])));
      setInRoom(Object.fromEntries(rows.map((r) => [r.room_id, r.roster_count ?? 0])));
      setServer(
        Object.fromEntries(
          rows.map((r) => [
            r.room_id,
            {
              state: r.state,
              mode: r.mode,
              grants: r.grants ?? [],
              queue: r.queue ?? [],
              priority_policy: (r as { priority_policy?: boolean }).priority_policy === true,
              grant_sources: (r as { grant_sources?: string[] }).grant_sources ?? [],
            },
          ]),
        ),
      );
      setError(null);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  }, []);

  useEffect(() => {
    void loadFloor();
  }, [loadFloor]);

  // 5 s = the prototype's Auto-refresh constant (portal-unified.html:2181).
  useEffect(() => {
    if (!autoRefresh) return;
    const t = setInterval(() => void loadFloor(), 5000);
    return () => clearInterval(t);
  }, [autoRefresh, loadFloor]);

  /**
   * Force-release returns the room's new floor JSON, so the row is patched from
   * the response (no second round-trip, no stale window). 409 means the floor was
   * already idle — re-read so the row says the truth either way.
   */
  const forceRelease = useCallback(
    async (roomId: string) => {
      try {
        const snap = await forceReleaseFloor(roomId);
        setServer((prev) => ({
          ...prev,
          [roomId]: {
            ...prev[roomId],
            mode: snap.mode,
            grants: snap.grants ?? [],
            queue: snap.queue ?? [],
          },
        }));
      } catch {
        void loadFloor();
      }
    },
    [loadFloor],
  );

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
          // force-release is admin-only (admin.rs: non-GET = admin): a dispatcher
          // would get 403, so the button is disabled with that reason instead of
          // offering a click that cannot act.
          onForceRelease={getRole() === 'admin' ? (id) => void forceRelease(id) : undefined}
          // Queue clear is dispatch-only on the wire; the board sends it over its
          // own socket and then asks for a re-read (the queue never rides the
          // broadcast wire, so the row would otherwise keep showing Q:n).
          canDispatch={['admin', 'dispatcher'].includes(getRole() ?? '')}
          onMutation={() => {
            window.setTimeout(() => void loadFloor(), FLOOR_MUTATION_SETTLE_MS);
          }}
          autoRefresh={autoRefresh}
          onToggleAutoRefresh={() => setAutoRefresh((v) => !v)}
        />
      )}
    </section>
  );
}