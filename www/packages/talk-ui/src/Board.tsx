// FloorBoard (talk-app T5) — the level-1 group list, aligned to the prototype
// `renderBoard()` row (intercom-board plan §3/§3b):
//
//   1 name + room id | 2 mode chip | 3 state + sub | 4 timer | 5 queue | 6 actions
//
// Rules carried over from design review (D295):
// - mode reads `Solo` / `Multi` (wire values stay exclusive/hybrid);
// - the counter is `N in room` (connected sessions), not "listening";
// - queue shows people, never a `0:0` clock (`Q 1 · 0:12`, empty → `Q 0`);
// - actions are icons with tooltips (prototype behaviour), revealed on hover
//   and always reachable by keyboard/touch via `:focus-within` / tap-anywhere;
// - a down connection is UNKNOWN, never idle (K discipline).
//
// Rendering only: state lives in BoardStore, styling in tokens (D4).
import type { BoardRoomSnapshot, FloorCommand } from '@mediaservo/client';
import { StatusGlyph } from '@mediaservo/react';
import type { GlyphShape, GlyphTone } from '@mediaservo/react';
import { useBoardStore } from './hooks';

export interface FloorBoardProps {
  /** Designated talk rooms (reference-stable — e.g. a state array). */
  rooms: string[];
  /** Display names by room id (prototype `name`; falls back to the id). */
  names?: Record<string, string>;
  /** Connected sessions per room (`/api/admin/floor` roster_count). */
  inRoom?: Record<string, number>;
  /**
   * Server-derived state per room (`/api/admin/floor` `state` + `mode` +
   * `grants`). This is the board's source of truth: the aggregate is read-only
   * and always complete, while per-room WS snapshots only exist after a join.
   */
  server?: Record<string, { state?: string; mode?: string | null; grants?: string[]; queue?: unknown[] }>;
  /** Open the level-2 session view for a room (board row click). */
  onOpenRoom?: (roomId: string) => void;
  className?: string;
}

interface RowPhase {
  tone: GlyphTone;
  shape: GlyphShape;
  label: string;
  /** Prototype `.floor-holder`: who is speaking, or the state word. */
  holder: string;
  /** Prototype `.floor-sub`: one line under the holder. */
  sub: string;
}

/** Derive the row's display state from the connection + latest floor frame. */
function derive(
  s: BoardRoomSnapshot,
  srv?: { state?: string; mode?: string | null; grants?: string[]; queue?: unknown[] },
): {
  phase: RowPhase;
  holders: string | null;
  queue: number | null;
  mode: string | null;
} {
  if (s.stale || s.conn !== 'connected') {
    // K discipline: a down connection is UNKNOWN, never idle.
    return {
      phase: { tone: 'unknown', shape: 'triangle', label: 'unknown — reconnecting', holder: 'Unknown', sub: 'state unknown — not idle' },
      holders: null, queue: null, mode: null,
    };
  }
  // Server aggregate wins: it is read-only and never misses a room, whereas
  // `lastEvent` only exists after this tab joined the room over WS.
  if (srv) {
    const holders = srv.grants?.length ? srv.grants.join(' + ') : null;
    const queue = srv.queue?.length ?? 0;
    const mode = srv.mode ?? null;
    if (holders) {
      return {
        phase: { tone: 'ok', shape: 'dot', label: `held: ${holders}`, holder: holders, sub: 'speaking' },
        holders, queue, mode,
      };
    }
    if (queue) {
      return {
        phase: { tone: 'warn', shape: 'seg', label: `queued (${queue})`, holder: 'Queued', sub: 'waiting for floor' },
        holders: null, queue, mode,
      };
    }
    if (srv.state === 'unknown') {
      return {
        phase: { tone: 'unknown', shape: 'triangle', label: 'unknown', holder: 'Unknown', sub: 'state unknown — not idle' },
        holders: null, queue, mode,
      };
    }
    return {
      phase: { tone: 'off', shape: 'ring', label: 'idle', holder: 'Idle', sub: 'floor free' },
      holders: null, queue, mode,
    };
  }

  const ev = s.lastEvent;
  if (!ev) {
    return {
      phase: { tone: 'off', shape: 'ring', label: 'idle', holder: 'Idle', sub: 'floor free' },
      holders: null, queue: null, mode: null,
    };
  }
  switch (ev.type) {
    case 'floor_state': {
      const mode = ev.snapshot.mode;
      const queue = ev.snapshot.queue?.length ?? null;
      if (ev.snapshot.grants.length) {
        const holders = ev.snapshot.grants.join(' + ');
        return {
          phase: { tone: 'ok', shape: 'dot', label: `held: ${holders}`, holder: holders, sub: 'speaking' },
          holders, queue, mode,
        };
      }
      if (queue) {
        return {
          phase: { tone: 'warn', shape: 'seg', label: `queued (${queue})`, holder: 'Queued', sub: 'waiting for floor' },
          holders: null, queue, mode,
        };
      }
      return {
        phase: { tone: 'off', shape: 'ring', label: 'idle', holder: 'Idle', sub: 'floor free' },
        holders: null, queue, mode,
      };
    }
    case 'floor_granted': {
      const holders = ev.grants.join(' + ');
      return {
        phase: { tone: 'ok', shape: 'dot', label: `held: ${holders}`, holder: holders, sub: 'speaking' },
        holders, queue: null, mode: null,
      };
    }
    case 'floor_taken':
      return {
        phase: { tone: 'ok', shape: 'dot', label: `held: ${ev.by}`, holder: ev.by, sub: 'speaking' },
        holders: ev.by, queue: null, mode: null,
      };
    case 'floor_queued':
      return {
        phase: { tone: 'warn', shape: 'seg', label: `queued (#${ev.position})`, holder: 'Queued', sub: 'waiting for floor' },
        holders: null, queue: null, mode: null,
      };
    case 'floor_idle':
      return {
        phase: { tone: 'off', shape: 'ring', label: 'idle', holder: 'Idle', sub: 'floor free' },
        holders: null, queue: null, mode: null,
      };
    case 'floor_denied':
      return {
        phase: { tone: 'danger', shape: 'triangle', label: `denied: ${ev.reason}`, holder: 'Denied', sub: ev.reason },
        holders: null, queue: null, mode: null,
      };
  }
}

/** Prototype `exclusive` / `hybrid` → plain words (wire values are untouched). */
const modeLabel = (mode: string | null): string =>
  mode === 'exclusive' ? 'Solo' : mode === 'hybrid' ? 'Multi' : (mode ?? '—');

/** `m:ss` for a hold that started `secs` ago. */
const fmtHold = (secs: number): string =>
  `${Math.floor(secs / 60)}:${String(secs % 60).padStart(2, '0')}`;

interface ActionSpec {
  key: string;
  glyph: string;
  label: string;
  tone?: 'ok' | 'danger';
  disabled: boolean;
  run: () => void;
}

function FloorRow({
  s,
  inRoom,
  name,
  srv,
  send,
  onOpen,
}: {
  s: BoardRoomSnapshot;
  inRoom: number;
  name: string;
  srv?: { state?: string; mode?: string | null; grants?: string[]; queue?: unknown[] };
  send: (roomId: string, cmd: FloorCommand) => void;
  onOpen?: (roomId: string) => void;
}) {
  const { phase, holders, queue, mode } = derive(s, srv);
  const down = s.stale || s.conn !== 'connected';
  const why = down ? 'connection down — state unknown' : undefined;

  const actions: ActionSpec[] = [
    {
      key: 'grant',
      glyph: '✓',
      label: 'Grant floor to dispatch',
      tone: 'ok',
      disabled: down || Boolean(holders),
      run: () => send(s.roomId, { type: 'floor_request' }),
    },
    {
      key: 'revoke',
      glyph: '✕',
      label: 'Revoke current holder',
      tone: 'danger',
      disabled: down || !holders,
      run: () => send(s.roomId, { type: 'floor_release' }),
    },
    {
      key: 'clear',
      glyph: '⌫',
      label: 'Clear: revoke floor and empty the queue',
      disabled: down || (!holders && !queue),
      run: () => send(s.roomId, { type: 'floor_release' }),
    },
    { key: 'priority', glyph: '⇡', label: 'Toggle priority queue policy', disabled: true, run: () => undefined },
    { key: 'monitor', glyph: '🎧', label: 'Monitor (listen) this group alongside others (max 4)', disabled: true, run: () => undefined },
  ];

  // Prototype: the timer only exists while someone speaks ("--:--" otherwise).
  const timer = holders ? fmtHold(0) : '--:--';

  return (
    <div
      className={`msr-board-row${down ? ' is-down' : ''}`}
      role="listitem"
      data-state={down ? 'unknown' : holders ? 'held' : queue ? 'queued' : 'idle'}
      onClick={onOpen ? () => onOpen(s.roomId) : undefined}
      onKeyDown={onOpen ? (e) => { if (e.key === 'Enter') onOpen(s.roomId); } : undefined}
      tabIndex={onOpen ? 0 : undefined}
      style={onOpen ? { cursor: 'pointer' } : undefined}
    >
      <div className="msr-col-name">
        <span className="msr-grp-name" title={name}>{name}</span>
        <span className="msr-grp-id">{s.roomId}</span>
      </div>

      <span className={`msr-mode-chip mode-${mode ?? 'none'}`}>{modeLabel(mode)}</span>

      <div className="msr-col-state">
        <StatusGlyph tone={phase.tone} shape={phase.shape} label={phase.label} />
        <div className="msr-state-text">
          <span className="msr-holder">{phase.holder}</span>
          <span className="msr-sub">
            {phase.sub}
            {inRoom > 0 && <span className="msr-inroom"> · {inRoom} in room</span>}
          </span>
        </div>
      </div>

      <span className={`msr-timer${holders ? ' is-live' : ''}`}>{timer}</span>

      <span className="msr-qdepth" title={queue ? `${queue} waiting` : 'queue empty'}>
        {queue ? `Q ${queue}` : 'Q 0'}
      </span>

      <span className="msr-row-actions" aria-label="group actions">
        {actions.map((a) => (
          <button
            key={a.key}
            type="button"
            className={`msr-act${a.tone ? ` act-${a.tone}` : ''}`}
            title={why ?? a.label}
            aria-label={a.label}
            disabled={a.disabled}
            onClick={(e) => {
              e.stopPropagation();
              a.run();
            }}
          >
            {a.glyph}
          </button>
        ))}
      </span>
    </div>
  );
}

export function FloorBoard({ rooms, names, inRoom, server, onOpenRoom, className = '' }: FloorBoardProps) {
  const { snap, send } = useBoardStore(rooms);
  if (!rooms.length) {
    return (
      <div className={['msr-board-empty', className].filter(Boolean).join(' ')} role="status">
        No designated talk rooms — the floor board is empty.
      </div>
    );
  }
  return (
    <div className={['msr-board', className].filter(Boolean).join(' ')}>
      <div className="msr-board-head" aria-hidden="true">
        <span>Group</span>
        <span>Mode</span>
        <span>State</span>
        <span>Timer</span>
        <span>Queue</span>
        <span>Actions</span>
      </div>
      <div role="list" aria-label="intercom rooms">
        {rooms.map((id) => {
          const s = snap.rooms[id];
          return s ? (
            <FloorRow key={id} s={s} inRoom={inRoom?.[id] ?? 0} name={names?.[id] ?? id} srv={server?.[id]} send={send} onOpen={onOpenRoom} />
          ) : (
            <FloorRow
              key={id}
              s={{ roomId: id, conn: 'connecting', stale: true, lastEvent: null, peerId: null }}
              inRoom={inRoom?.[id] ?? 0}
              name={names?.[id] ?? id}
              srv={server?.[id]}
              send={send}
              onOpen={onOpenRoom}
            />
          );
        })}
      </div>
      <div className="msr-board-legend">
        <span className="lg-item"><StatusGlyph tone="ok" shape="dot" label="held" />Held</span>
        <span className="lg-item"><StatusGlyph tone="warn" shape="seg" label="queued" />Queued</span>
        <span className="lg-item"><StatusGlyph tone="off" shape="ring" label="idle" />Idle</span>
        <span className="lg-item"><StatusGlyph tone="unknown" shape="triangle" label="unknown" />Unknown</span>
        <span className="lg-actions">click a row to open · Esc to go back</span>
      </div>
    </div>
  );
}