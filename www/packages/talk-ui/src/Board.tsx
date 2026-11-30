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
import { useState, type ReactNode } from 'react';
import type { BoardRoomSnapshot, FloorCommand } from '@mediaservo/client';
import { StatusGlyph } from '@mediaservo/react';
import type { GlyphShape, GlyphTone } from '@mediaservo/react';
import { useBoardStore } from './hooks';

/**
 * Prototype icon paths, copied verbatim from portal-unified.html symbols
 * (#i-check / #i-mic-off / #i-trash / #i-star / #i-tower). Do not swap these for
 * an icon library: shape parity is part of the design contract (C73).
 */
const ICON_PATHS: Record<string, ReactNode> = {
  check: <path d="M5 12.5l4.5 4.5L19 7.5" />,
  micOff: <><rect x="9" y="3" width="6" height="11" rx="3" /><path d="M5 11a7 7 0 0 0 14 0M12 18v3M4 4l16 16" /></>,
  trash: <><path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13" /><path d="M10 11v6M14 11v6" /></>,
  star: <path d="M12 3l2.7 5.6 6.1.9-4.4 4.3 1 6.1-5.4-2.9-5.4 2.9 1-6.1L3.2 9.5l6.1-.9z" />,
  tower: <><path d="M4 13a8 8 0 0 1 16 0" /><rect x="3" y="13" width="4" height="6" rx="1" /><rect x="17" y="13" width="4" height="6" rx="1" /><path d="M19 19a3 3 0 0 1-3 3h-3" /></>,
};

/** Prototype `.ic` glyph: 24-grid path, 1.8 stroke, no fill. */
function ActionIcon({ name }: { name: keyof typeof ICON_PATHS }) {
  return (
    <svg className="msr-ic" viewBox="0 0 24 24" aria-hidden="true" focusable="false">
      {ICON_PATHS[name]}
    </svg>
  );
}

export interface FloorBoardProps {
  /** Designated talk rooms (reference-stable — e.g. a state array). */
  rooms: string[];
  /** Display names by room id (prototype `name`; falls back to the id). */
  names?: Record<string, string>;
  /**
   * Connected sessions per room (`/api/admin/floor` roster_count). This is the
   * ONLY trustworthy source: the board opens a WS per room to stream floor
   * state, so counting that room's own roster would include this tab and show
   * a phantom "+1" in every row (D295: never let the observer inflate it).
   */
  inRoom?: Record<string, number>;
  /**
   * Server-derived state per room (`/api/admin/floor` `state` + `mode` +
   * `grants`). This is the board's source of truth: the aggregate is read-only
   * and always complete, while per-room WS snapshots only exist after a join.
   */
  server?: Record<
    string,
    {
      state?: string;
      mode?: string | null;
      grants?: string[];
      queue?: unknown[];
      priority_policy?: boolean;
      grant_sources?: string[];
    }
  >;
  /** Open the level-2 session view for a room (board row click). */
  onOpenRoom?: (roomId: string) => void;
  /**
   * Force-release another peer's floor (admin REST). Without it the action is
   * disabled and says so — the row never offers a button that cannot act.
   */
  onForceRelease?: (roomId: string) => void;
  /** Dispatch-only actions (queue clear, priority policy). */
  canDispatch?: boolean;
  /** Called after a queue mutation so the aggregate is re-read. */
  onMutation?: () => void;
  /** Legend chip state: the 5 s aggregate re-read. */
  autoRefresh?: boolean;
  onToggleAutoRefresh?: () => void;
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

/**
 * One row action. The shape is the honesty contract (V59 A2/A3): a slot either
 * has a `run` and can be pressed, or it is disabled and carries a `why` that
 * says what the SERVER cannot do. There is no third state.
 */
interface ActionSpec {
  key: string;
  /** Undefined = the invisible `.act-ph` slot (prototype geometry). */
  icon?: keyof typeof ICON_PATHS;
  label?: string;
  /** Tooltip override (the armed state of a destructive action says so). */
  title?: string;
  tone?: 'ok' | 'danger';
  enabled?: boolean;
  /** `aria-pressed` for a toggle (undefined = not a toggle). */
  pressed?: boolean;
  why?: string;
  run?: () => void;
}

function FloorRow({
  s,
  inRoom,
  name,
  srv,
  send,
  onOpen,
  onForceRelease,
  canDispatch,
  onMutation,
  roster,
}: {
  s: BoardRoomSnapshot;
  inRoom?: number;
  name: string;
  srv?: {
    state?: string;
    mode?: string | null;
    grants?: string[];
    queue?: unknown[];
    priority_policy?: boolean;
    grant_sources?: string[];
  };
  send: (roomId: string, cmd: FloorCommand) => void;
  onOpen?: (roomId: string) => void;
  onForceRelease?: (roomId: string) => void;
  canDispatch?: boolean;
  onMutation?: () => void;
  /** Presence for this room (BoardStore parses room_peers): ids -> names. */
  roster?: Record<string, { username?: string; device_id?: string }>;
}) {
  const { phase, holders, queue, mode } = derive(s, srv);
  // V60 (O2=A): the aggregate only carries peer ids. The board already receives
  // the roster over its own connection, so holder ids are shown as names when
  // known (device sessions have no username -> device id; unknown -> the id).
  const nameOf = (peerId: string): string =>
    roster?.[peerId]?.username ?? roster?.[peerId]?.device_id ?? peerId;
  /** V60: is any current grant a synthetic source? Then say so, not a name. */
  const sourceOf = (peerId: string): string | undefined => {
    const i = srv?.grants?.indexOf(peerId) ?? -1;
    return i >= 0 ? srv?.grant_sources?.[i] : undefined;
  };
  const syntheticHolder = holders
    ? holders.split(' + ').some((id) => sourceOf(id) === 'synthetic')
    : false;
  const holderText = syntheticHolder
    ? 'Synthetic'
    : holders
      ? holders.split(' + ').map((id) => nameOf(id)).join(' + ')
      : phase.holder;
  // Destructive actions arm on the first click (prototype shows a confirm dialog;
  // a two-click arm is the same guarantee without a modal).
  const [clearArmed, setClearArmed] = useState(false);
  const down = s.stale || s.conn !== 'connected';
  // Prototype order and slots: grant | revoke | clear | priority | (disband
  // or placeholder) | monitor. Only temporary groups can be disbanded, which
  // this board never creates -> slot 5 is the invisible `.act-ph`.
  // Prototype order: grant | revoke | clear | priority | (disband/placeholder) |
  // monitor. Every entry below maps to a real capability, or to the exact reason
  // the capability does not exist (force-release REST is admin-only; the queue
  // cannot be emptied because the reducer's Release/ForceRelease never touch it;
  // priority is per-peer on the wire; monitoring is the read-only observer story).
  const DOWN = 'connection down — state unknown';
  const actions: ActionSpec[] = [
    {
      key: 'grant',
      icon: 'check',
      label: 'Grant floor to dispatch',
      tone: 'ok',
      enabled: !down && !holders,
      why: down ? DOWN : holders ? `Floor already held by ${holders} — revoke first.` : undefined,
      run: () => send(s.roomId, { type: 'floor_request' }),
    },
    {
      key: 'revoke',
      icon: 'micOff',
      label: 'Revoke current holder',
      tone: 'danger',
      enabled: !down && Boolean(holders) && Boolean(onForceRelease),
      why: down ? DOWN : !holders ? 'No one holds the floor.' : 'force-release needs the admin API.',
      run: () => onForceRelease?.(s.roomId),
    },
    {
      key: 'clear',
      icon: 'trash',
      // Honest scope: the prototype's Clear also revokes the holder, which needs
      // a separate admin-only force-release; here it only empties the queue.
      label: 'Clear the waiting queue',
      title: clearArmed
        ? 'Confirm — click again to empty the queue for everyone'
        : 'Dispatcher clear: empty the waiting queue',
      enabled: !down && Boolean(canDispatch),
      why: down ? DOWN : canDispatch ? undefined : 'queue clear needs a dispatch account',
      run: () => {
        if (!clearArmed) {
          setClearArmed(true);
          window.setTimeout(() => setClearArmed(false), 3000);
          return;
        }
        setClearArmed(false);
        send(s.roomId, { type: 'floor_queue_clear' });
        onMutation?.();
      },
    },
    {
      key: 'priority',
      icon: 'star',
      label: 'Toggle priority queue policy',
      // ON = queued requests honour their priority; OFF = strictly FIFO.
      pressed: srv?.priority_policy === true,
      enabled: !down && Boolean(canDispatch),
      why: down ? DOWN : canDispatch ? undefined : 'priority policy needs a dispatch account',
      run: () => {
        send(s.roomId, { type: 'floor_priority_policy', on: srv?.priority_policy !== true });
        onMutation?.();
      },
    },
    { key: 'disband' },
    {
      key: 'monitor',
      icon: 'tower',
      label: 'Monitor (listen) this group alongside others (max 4)',
      enabled: false,
      why: 'The board is a read-only observer surface (D295).',
    },
  ];

  // Prototype: a live hold shows `mm:ss` (green); otherwise the placeholder.
  const timer = holders ? fmtHold(0) : '--:--';

  return (
    <div
      className={`msr-board-row${down ? ' is-down' : ''}${!down && holders ? ' is-held' : ''}`}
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

      <span className={`msr-mode-chip mode-${modeLabel(mode).toLowerCase()}`} title={mode ? `${mode} — ${mode === 'exclusive' ? 'one speaker at a time' : 'several may speak at once'}` : undefined}>
        {modeLabel(mode)}
      </span>

      <div className="msr-col-state">
        <StatusGlyph tone={phase.tone} shape={phase.shape} label={phase.label} />
        <div className="msr-state-text">
          <span className="msr-holder">{holderText}</span>
          <span className="msr-sub">
            {phase.sub}
            {typeof inRoom === 'number' && inRoom > 0 && (
              <span className="msr-inroom"> · {inRoom} in room</span>
            )}
          </span>
        </div>
      </div>

      <span className={`msr-timer${holders ? '' : ' is-idle'}`}>{timer}</span>

      <span className="msr-qdepth" title={queue ? `${queue} waiting` : 'queue empty'}>
        {queue ? `Q:${queue}` : 'Q:0'}
      </span>

      <span className="msr-row-actions" role="group" aria-label="group actions">
        {actions.map((a) =>
          a.icon ? (
            <button
              key={a.key}
              type="button"
              className={`msr-act${a.tone ? ` act-${a.tone}` : ''}`}
              title={a.why ?? a.title ?? a.label}
              aria-label={a.label}
              aria-pressed={a.pressed}
              disabled={!a.enabled}
              onClick={(e) => {
                e.stopPropagation();
                a.run?.();
              }}
            >
              <ActionIcon name={a.icon} />
            </button>
          ) : (
            <span key={a.key} className="msr-act-ph" aria-hidden="true" />
          ),
        )}
      </span>
    </div>
  );
}

export function FloorBoard({
  rooms,
  names,
  inRoom,
  server,
  onOpenRoom,
  onForceRelease,
  canDispatch,
  onMutation,
  autoRefresh,
  onToggleAutoRefresh,
  className = '',
}: FloorBoardProps) {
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
      <div role="list" aria-label="intercom rooms">
        {rooms.map((id) => {
          const s = snap.rooms[id];
          return s ? (
            <FloorRow
              key={id}
              s={s}
              inRoom={inRoom?.[id]}
              name={names?.[id] ?? id}
              srv={server?.[id]}
              send={send}
              onOpen={onOpenRoom}
              onForceRelease={onForceRelease}
              canDispatch={canDispatch}
              onMutation={onMutation}
              roster={snap.roster[id]}
            />
          ) : (
            <FloorRow
              key={id}
              s={{ roomId: id, conn: 'connecting', stale: true, lastEvent: null, peerId: null }}
              inRoom={inRoom?.[id]}
              name={names?.[id] ?? id}
              srv={server?.[id]}
              send={send}
              onOpen={onOpenRoom}
              onForceRelease={onForceRelease}
              canDispatch={canDispatch}
              onMutation={onMutation}
              roster={snap.roster[id]}
            />
          );
        })}
      </div>
      <div className="msr-board-legend">
        <span className="lg-item"><StatusGlyph tone="ok" shape="dot" label="held" />Held</span>
        <span className="lg-item"><StatusGlyph tone="warn" shape="seg" label="queued" />Queued</span>
        <span className="lg-item"><StatusGlyph tone="off" shape="ring" label="idle" />Idle</span>
        <span className="lg-item"><StatusGlyph tone="unknown" shape="triangle" label="unknown" />Unknown</span>
        {/* V59: the prototype footer's two chip buttons. Auto-refresh is real
            (5 s re-read of the aggregate); Temp group has no create-room API. */}
        <span className="lg-spacer" />
        <button
          type="button"
          className="msr-chip-btn"
          disabled
          title="Not available: the server has no create-room API"
        >
          Temp group
        </button>
        <button
          type="button"
          className={`msr-chip-btn${autoRefresh ? ' on' : ''}`}
          aria-pressed={Boolean(autoRefresh)}
          disabled={!onToggleAutoRefresh}
          title="Re-read the floor aggregate every 5 s"
          onClick={onToggleAutoRefresh}
        >
          Auto-refresh
        </button>
        <span className="lg-actions">click a row to open · Esc to go back</span>
      </div>
    </div>
  );
}