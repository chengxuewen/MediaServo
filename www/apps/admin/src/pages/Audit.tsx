import { useCallback, useEffect, useState } from 'react';
import { Button, Input } from '@mediaservo/react';
import {
  fetchCapabilities,
  getAuditEvents,
  type AuditEventEntry,
  type AuditListResponse,
  type AuthCapabilities,
} from '../api/client';
import { accessStateCopy, deriveAccessState } from '../api/client';

const PAGE_SIZE = 50;

function actorOf(ev: AuditEventEntry): string {
  const v = ev.actor ?? ev.username ?? ev.peer_id ?? ev.user;
  return typeof v === 'string' && v ? v : '—';
}

function detailOf(ev: AuditEventEntry): string {
  const { kind: _k, ts: _t, seq: _s, ...rest } = ev;
  const entries = Object.entries(rest).filter(([, v]) => v !== null && v !== undefined && v !== '');
  if (entries.length === 0) return '—';
  return entries.map(([k, v]) => `${k}=${typeof v === 'string' ? v : JSON.stringify(v)}`).join(' · ');
}

function utc(ts: number): string {
  if (!Number.isFinite(ts)) return '—';
  return new Date(ts * 1000).toISOString().replace('T', ' ').slice(0, 19) + ' UTC';
}

export default function Audit() {
  const [data, setData] = useState<AuditListResponse | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [kind, setKind] = useState('');
  const [appliedKind, setAppliedKind] = useState('');
  const [offset, setOffset] = useState(0);
  const [caps, setCaps] = useState<AuthCapabilities | null>(null);
  const [capsError, setCapsError] = useState(false);
  const [refreshTick, setRefreshTick] = useState(0);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const resp = await getAuditEvents({ limit: PAGE_SIZE, offset, kind: appliedKind || undefined });
      setData(resp);
      setError(null);
    } catch (e) {
      setError(e instanceof Error ? e.message : 'Failed to load audit events');
    } finally {
      setLoading(false);
    }
  }, [offset, appliedKind]);

  useEffect(() => { load(); }, [load, refreshTick]);

  useEffect(() => {
    fetchCapabilities()
      .then((c) => setCaps(c))
      .catch(() => setCapsError(true));
  }, []);

  const applyFilter = () => {
    setOffset(0);
    setAppliedKind(kind.trim());
  };

  const events = data?.events ?? [];
  const hasMore = data ? (typeof data.total === 'number' ? offset + data.count < data.total : data.count === PAGE_SIZE) : false;
  const state = caps ? deriveAccessState(caps) : null;
  const providerDegraded = state === 'degraded' || capsError;

  return (
    <section>
      <div style={{ display: 'flex', alignItems: 'center', gap: 'var(--ms-space-3)', flexWrap: 'wrap' }}>
        <h1 style={{ margin: 0 }}>Audit</h1>
        <span style={{ flex: 1 }} />
        <Input
          placeholder="Filter by event kind…"
          aria-label="Filter by event kind"
          value={kind}
          onChange={(e) => setKind(e.target.value)}
          onKeyDown={(e) => { if (e.key === 'Enter') applyFilter(); }}
          style={{ flex: '0 0 220px' }}
        />
        <Button onClick={applyFilter}>Apply filter</Button>
        <Button onClick={() => setRefreshTick((n) => n + 1)}>Refresh</Button>
      </div>

      <p role="note" style={{ color: 'var(--ms-color-text-muted)', fontSize: 'var(--ms-font-size-sm)', margin: 'var(--ms-space-2) 0 var(--ms-space-2)' }}>
        Source: <strong>{data?.source ?? '…'}</strong> · Retention: {data?.retention ?? '…'} · Admin-only query
      </p>

      {providerDegraded && (
        <div role="alert" style={{ border: '1px solid var(--ms-color-warning)', borderRadius: 'var(--ms-radius-md)', padding: 'var(--ms-space-2) var(--ms-space-3)', marginBottom: 'var(--ms-space-3)', color: 'var(--ms-color-warning)', fontSize: 'var(--ms-font-size-sm)' }}>
          Provider status: {caps ? accessStateCopy(deriveAccessState(caps)).title : 'capabilities unavailable'}. Local audit remains the security source of truth.
        </div>
      )}

      {error && (
        <p role="alert" style={{ color: 'var(--ms-color-danger)' }}>
          {error} <Button size="sm" onClick={() => setRefreshTick((n) => n + 1)}>Retry</Button>
        </p>
      )}
      {loading && !data && <p role="status">Loading audit events…</p>}
      {!loading && data && events.length === 0 && (
        <p role="status" style={{ color: 'var(--ms-color-text-muted)' }}>No audit events match.</p>
      )}

      {events.length > 0 && (
        <div style={{ overflowX: 'auto' }}>
          <table style={{ width: '100%', borderCollapse: 'collapse', fontSize: 'var(--ms-font-size-sm)' }}>
            <thead>
              <tr style={{ textAlign: 'left', borderBottom: '1px solid var(--ms-color-border)' }}>
                <th scope="col" style={{ padding: '6px 8px' }}>Time (UTC)</th>
                <th scope="col" style={{ padding: '6px 8px' }}>Actor</th>
                <th scope="col" style={{ padding: '6px 8px' }}>Action</th>
                <th scope="col" style={{ padding: '6px 8px' }}>Result / details</th>
              </tr>
            </thead>
            <tbody>
              {events.map((ev, i) => (
                <tr key={`${ev.seq ?? i}-${ev.ts}-${ev.kind}`} style={{ borderBottom: '1px solid var(--ms-color-border-subtle)' }}>
                  <td style={{ padding: '6px 8px', whiteSpace: 'nowrap', fontFamily: 'var(--ms-font-family-mono)' }}>{utc(ev.ts)}</td>
                  <td style={{ padding: '6px 8px', fontFamily: 'var(--ms-font-family-mono)' }}>{actorOf(ev)}</td>
                  <td style={{ padding: '6px 8px' }}>{ev.kind}</td>
                  <td style={{ padding: '6px 8px', color: 'var(--ms-color-text-secondary)', wordBreak: 'break-word' }}>{detailOf(ev)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}

      <div style={{ display: 'flex', alignItems: 'center', gap: 'var(--ms-space-2)', marginTop: 'var(--ms-space-3)' }}>
        <Button size="sm" disabled={offset === 0} disabledReason="First page" onClick={() => setOffset(Math.max(0, offset - PAGE_SIZE))}>Previous</Button>
        <span style={{ fontSize: 'var(--ms-font-size-xs)', color: 'var(--ms-color-text-tertiary)' }}>
          Showing {events.length} event(s){offset > 0 ? ` from offset ${offset}` : ''}
        </span>
        <Button size="sm" disabled={!hasMore} disabledReason="Last page" onClick={() => setOffset(offset + PAGE_SIZE)}>Next</Button>
      </div>
    </section>
  );
}
