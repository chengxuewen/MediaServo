// M6 / UI-3 (devices.html U1): unified devices + pending queue + enroll tokens.
// No PSK/shared-secret register form; credentials are enrollment tokens or reset-key.
import { useCallback, useEffect, useMemo, useState } from 'react';
import {
  Button,
  Confirm,
  Input,
  Modal,
  Table,
  TBody,
  TD,
  TH,
  THead,
  TR,
} from '@mediaservo/react';
import {
  approvePendingDevice,
  getAdminDevices,
  getPendingDevices,
  getVehicleStatus,
  issueEnrollmentTokens,
  listEnrollmentTokens,
  patchDevice,
  resetDeviceKey,
  restoreDevice,
  revokeDevice,
  revokeEnrollmentToken,
  type AdminDevice,
  type EnrollmentTokenView,
  type IssueEnrollmentResponse,
  type PendingDevice,
  type StatusReport,
} from '../api/client';
import ActiveDevices from '../components/ActiveDevices';
import { useDevices } from '../hooks/useDevices';
import { cameraStatusLabel, fleetCounts, telemetrySummary } from '../fleet';
import { AlertTriangle, Check, Copy, Download, Plus } from 'lucide-react';

const monoStyle = { fontFamily: 'var(--ms-font-family-mono)' } as const;

function fmtAgo(firstSeenMs: number): string {
  const secs = Math.max(0, Math.floor((Date.now() - firstSeenMs) / 1000));
  if (secs < 60) return `${secs}s ago`;
  if (secs < 3600) return `${Math.floor(secs / 60)}m ago`;
  return `${Math.floor(secs / 3600)}h ${Math.floor((secs % 3600) / 60)}m ago`;
}

function utc(ts: number | null | undefined): string {
  if (!ts || !Number.isFinite(ts)) return '—';
  return new Date(ts * 1000).toISOString().replace('T', ' ').slice(0, 19) + ' UTC';
}

const REVOKE_SEMANTICS = 'Revoking immediately disconnects the device and its active server-side WS/SFU/signaling sessions, and refuses new connections. Local FrameBus/link tokens on the device are not revoked remotely — rotate them separately (short TTL limits exposure). This cannot be undone without restoring the tombstone.';
const RESET_KEY_SEMANTICS = 'Reset key clears the registered public key, immediately disconnects active server-side sessions, and issues a one-time pre-bound enrollment token for the same device_id. On the host run `mediaservo-host identity rotate-key` (keeps identity.json/device_id, writes a new signing.pem 0600), then `mediaservo-host enroll --token-file <file>` or stdin. Local FrameBus/link tokens are not revoked remotely.';

const STATUS_FILTERS = ['all', 'approved', 'awaiting', 'revoked'] as const;
type StatusFilter = typeof STATUS_FILTERS[number];

interface LabelRow { key: string; value: string }

function labelsToRows(labels: Record<string, string>): LabelRow[] {
  const rows = Object.entries(labels).map(([key, value]) => ({ key, value }));
  return rows.length ? rows : [];
}

function rowsToLabels(rows: LabelRow[]): Record<string, string> {
  const out: Record<string, string> = {};
  for (const r of rows) {
    if (r.key.trim()) out[r.key.trim()] = r.value.trim();
  }
  return out;
}

function csvDownload(csv: string) {
  const blob = new Blob([csv], { type: 'text/csv;charset=utf-8' });
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = `enrollment-tokens-${Date.now()}.csv`;
  document.body.appendChild(a);
  a.click();
  a.remove();
  URL.revokeObjectURL(url);
}

export default function Devices({ initialQuery = '' }: { initialQuery?: string }) {
  const [devices, setDevices] = useState<AdminDevice[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [actionMsg, setActionMsg] = useState<{ type: 'success' | 'error'; text: string } | null>(null);
  const [query, setQuery] = useState(initialQuery);
  const [statusFilter, setStatusFilter] = useState<StatusFilter>('all');
  const [lens, setLens] = useState<'all' | 'fleet'>('all');
  const [reports, setReports] = useState<{ room_id: string; report: StatusReport }[]>([]);
  const { devices: activeDevices } = useDevices();

  // drawer
  const [selected, setSelected] = useState<AdminDevice | null>(null);
  const [editName, setEditName] = useState('');
  const [editNote, setEditNote] = useState('');
  const [editLabels, setEditLabels] = useState<LabelRow[]>([]);
  const [saveError, setSaveError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  // confirmations + busy
  const [revoking, setRevoking] = useState<AdminDevice | null>(null);
  const [resetting, setResetting] = useState<AdminDevice | null>(null);
  const [busy, setBusy] = useState<string | null>(null);

  // pending approval
  const [pending, setPending] = useState<PendingDevice[]>([]);
  const [pendingError, setPendingError] = useState<string | null>(null);
  const [pendingNames, setPendingNames] = useState<Record<string, string>>({});
  const [pendingBusy, setPendingBusy] = useState<string | null>(null);

  // enrollment tokens
  const [tokens, setTokens] = useState<EnrollmentTokenView[]>([]);
  const [tokensError, setTokensError] = useState<string | null>(null);
  const [issueCount, setIssueCount] = useState('1');
  const [issueTtl, setIssueTtl] = useState('86400');
  const [issueBound, setIssueBound] = useState('');
  const [issueLabel, setIssueLabel] = useState('');
  const [issueBusy, setIssueBusy] = useState(false);
  const [issueError, setIssueError] = useState<string | null>(null);
  const [issued, setIssued] = useState<IssueEnrollmentResponse | null>(null);
  const [issuedSaved, setIssuedSaved] = useState(false);
  const [issuedDiscardOpen, setIssuedDiscardOpen] = useState(false);
  const [revokingToken, setRevokingToken] = useState<string | null>(null);

  const fetchDevices = useCallback(async () => {
    try {
      const data = await getAdminDevices();
      setDevices(data.devices);
      setError(null);
    } catch (e) {
      setError(e instanceof Error ? e.message : 'Failed to fetch devices');
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => { fetchDevices(); }, [fetchDevices]);

  const fetchPending = useCallback(async () => {
    try {
      const data = await getPendingDevices();
      setPending(data.pending);
      setPendingError(null);
    } catch (e) {
      setPendingError(e instanceof Error ? e.message : 'Failed to fetch pending devices');
    }
  }, []);

  useEffect(() => {
    fetchPending();
    const interval = setInterval(fetchPending, 5000);
    return () => clearInterval(interval);
  }, [fetchPending]);

  const fetchTokens = useCallback(async () => {
    try {
      const data = await listEnrollmentTokens();
      setTokens(data.tokens);
      setTokensError(null);
    } catch (e) {
      setTokensError(e instanceof Error ? e.message : 'Failed to fetch enrollment tokens');
    }
  }, []);

  useEffect(() => { fetchTokens(); }, [fetchTokens]);

  useEffect(() => {
    let alive = true;
    const pull = () => getVehicleStatus().then((r) => { if (alive) setReports(r.vehicles); }).catch(() => { /* lens degrades to empty */ });
    pull();
    const interval = setInterval(pull, 15000);
    return () => { alive = false; clearInterval(interval); };
  }, []);

  // keep selected in sync with refreshed list
  useEffect(() => {
    if (!selected) return;
    const fresh = devices.find((d) => d.device_id === selected.device_id);
    if (fresh && fresh !== selected) setSelected(fresh);
  }, [devices, selected]);

  const openDrawer = (d: AdminDevice) => {
    setSelected(d);
    setEditName(d.name ?? '');
    setEditNote(d.note ?? '');
    setEditLabels(labelsToRows(d.labels ?? {}));
    setSaveError(null);
  };

  const handleSave = async () => {
    if (!selected || saving) return;
    setSaving(true);
    setSaveError(null);
    try {
      await patchDevice(selected.device_id, {
        name: editName.trim() ? editName.trim() : null,
        note: editNote,
        labels: rowsToLabels(editLabels),
      });
      setActionMsg({ type: 'success', text: `Device ${selected.device_id} updated` });
      await fetchDevices();
    } catch (e) {
      setSaveError(e instanceof Error ? e.message : 'Update failed');
    } finally {
      setSaving(false);
    }
  };

  const handleRevoke = async () => {
    if (!revoking) return;
    const id = revoking.device_id;
    setBusy(id);
    try {
      await revokeDevice(id);
      setActionMsg({ type: 'success', text: `Device ${id} revoked — active sessions disconnected` });
      setRevoking(null);
      setSelected(null);
      await fetchDevices();
      await fetchTokens();
    } catch (e) {
      setActionMsg({ type: 'error', text: e instanceof Error ? e.message : 'Revoke failed' });
      setRevoking(null);
    } finally {
      setBusy(null);
    }
  };

  const handleRestore = async (d: AdminDevice) => {
    if (busy) return;
    setBusy(d.device_id);
    try {
      await restoreDevice(d.device_id);
      setActionMsg({ type: 'success', text: `Device ${d.device_id} restored from tombstone` });
      await fetchDevices();
    } catch (e) {
      setActionMsg({ type: 'error', text: e instanceof Error ? e.message : 'Restore failed' });
    } finally {
      setBusy(null);
    }
  };

  const handleResetKey = async () => {
    if (!resetting) return;
    const id = resetting.device_id;
    setBusy(id);
    try {
      const resp = await resetDeviceKey(id);
      setResetting(null);
      setActionMsg({
        type: 'success',
        text: resp.enroll_token
          ? `Key reset for ${id} — one-time pre-bound enrollment token issued (shown once below)`
          : `Key reset for ${id} — no enrollment token available (run host enroll for this device)`,
      });
      if (resp.enroll_token) {
        setIssued({
          tokens: [{
            prefix: resp.prefix ?? '',
            token: resp.enroll_token,
            expires_at: resp.expires_at ?? 0,
            bound_device_id: id,
          }],
          csv: `prefix,token,expires_at,bound_device_id\n${resp.prefix ?? ''},${resp.enroll_token},${resp.expires_at ?? ''},${id}\n`,
          count: 1,
          note: resp.note,
        });
        setIssuedSaved(false);
      }
      await fetchDevices();
      await fetchTokens();
    } catch (e) {
      setActionMsg({ type: 'error', text: e instanceof Error ? e.message : 'Reset key failed' });
      setResetting(null);
    } finally {
      setBusy(null);
    }
  };

  const handleApprove = async (deviceId: string) => {
    if (pendingBusy) return;
    setPendingBusy(deviceId);
    try {
      const resp = await approvePendingDevice(deviceId, pendingNames[deviceId]);
      setPendingNames((prev) => { const next = { ...prev }; delete next[deviceId]; return next; });
      setActionMsg({ type: 'success', text: `${resp.device_id} approved — ${resp.note ?? 'pending entry admitted'}` });
      await fetchPending();
      await fetchDevices();
    } catch (e) {
      setActionMsg({ type: 'error', text: e instanceof Error ? e.message : 'Approve failed' });
    } finally {
      setPendingBusy(null);
    }
  };

  const handleIssue = async () => {
    if (issueBusy) return;
    const count = Number(issueCount);
    if (!Number.isInteger(count) || count < 1 || count > 50) {
      setIssueError('Count must be an integer between 1 and 50');
      return;
    }
    const ttl = Number(issueTtl);
    if (!Number.isInteger(ttl) || ttl < 3600 || ttl > 604800) {
      setIssueError('TTL must be between 1 hour and 7 days');
      return;
    }
    setIssueBusy(true);
    setIssueError(null);
    try {
      const resp = await issueEnrollmentTokens({
        count,
        ttl_secs: ttl,
        bound_device_id: issueBound.trim() || undefined,
        label: issueLabel.trim() || undefined,
      });
      setIssued(resp);
      setIssuedSaved(false);
      setIssueBound('');
      setIssueLabel('');
      await fetchTokens();
    } catch (e) {
      setIssueError(e instanceof Error ? e.message : 'Issue failed');
    } finally {
      setIssueBusy(false);
    }
  };

  const handleRevokeToken = async (prefix: string) => {
    if (revokingToken) return;
    setRevokingToken(prefix);
    try {
      await revokeEnrollmentToken(prefix);
      setActionMsg({ type: 'success', text: `Enrollment token ${prefix} revoked` });
      await fetchTokens();
    } catch (e) {
      setActionMsg({ type: 'error', text: e instanceof Error ? e.message : 'Revoke token failed' });
    } finally {
      setRevokingToken(null);
    }
  };

  const copyIssued = async () => {
    if (!issued) return;
    try {
      await navigator.clipboard.writeText(issued.csv);
      setIssuedSaved(true);
    } catch {
      setIssueError('Clipboard unavailable — use Download CSV or select the token manually');
    }
  };

  const downloadIssued = () => {
    if (!issued) return;
    csvDownload(issued.csv);
    setIssuedSaved(true);
  };

  const requestCloseIssued = () => {
    if (issuedSaved) setIssued(null);
    else setIssuedDiscardOpen(true);
  };

  const q = query.trim().toLowerCase();
  const duplicateNames = useMemo(() => {
    const counts = new Map<string, number>();
    for (const d of devices) {
      const n = (d.name ?? '').trim().toLowerCase();
      if (n) counts.set(n, (counts.get(n) ?? 0) + 1);
    }
    return counts;
  }, [devices]);

  const rows = devices.filter((d) => {
    if (statusFilter !== 'all' && d.status !== statusFilter) return false;
    if (!q) return true;
    const inv = d.inventory ? `${d.inventory.serial ?? ''} ${d.inventory.model ?? ''} ${d.inventory.os ?? ''} ${(d.inventory.macs ?? []).join(' ')}` : '';
    return `${d.device_id} ${d.name ?? ''} ${d.note ?? ''} ${Object.entries(d.labels ?? {}).map(([k, v]) => `${k}=${v}`).join(' ')} ${d.last_ip ?? ''} ${inv}`
      .toLowerCase()
      .includes(q);
  });
  const fleetSet = new Set(reports.map((r) => r.room_id));
  const lensRows = lens === 'fleet' ? rows.filter((d) => fleetSet.has(d.device_id)) : rows;
  const counts = fleetCounts(reports, new Set(activeDevices.map((d) => d.device_id)));
  const strip = [
    { k: 'Vehicles', v: counts.n },
    { k: 'Signal lost', v: counts.x, c: 'var(--ms-color-danger)' },
    { k: 'Agent unreachable', v: counts.y, c: 'var(--ms-color-warning)' },
    { k: 'Stalled topics', v: counts.z, c: 'var(--ms-color-warning)' },
    { k: 'Down processes', v: counts.w, c: 'var(--ms-color-danger)' },
  ];

  const selectedDuplicate = selected?.name && (duplicateNames.get(selected.name.trim().toLowerCase()) ?? 0) > 1;

  if (loading) return <div className="loading">Loading...</div>;
  if (error && devices.length === 0) {
    return (
      <div className="error" role="alert">
        {error} <Button size="sm" onClick={fetchDevices}>Retry</Button>
      </div>
    );
  }

  return (
    <section>
      <div style={{ display: 'flex', alignItems: 'center', gap: 'var(--ms-space-3)', flexWrap: 'wrap' }}>
        <h1 style={{ margin: 0 }}>Devices</h1>
        <span style={{ flex: 1 }} />
        <Input
          placeholder="Search devices…"
          aria-label="Search devices"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          style={{ flex: '0 0 220px' }}
        />
      </div>
      <p role="note" style={{ color: 'var(--ms-color-text-muted)', fontSize: 'var(--ms-font-size-sm)', margin: 'var(--ms-space-2) 0 var(--ms-space-3)' }}>
        Enrollment, approval &amp; credentials — device identity (Ed25519) only; shared secrets are retired.
      </p>

      {actionMsg && (
        <p role={actionMsg.type === 'success' ? 'status' : 'alert'}
          style={{ color: actionMsg.type === 'success' ? 'var(--ms-color-success)' : 'var(--ms-color-danger)', fontSize: 'var(--ms-font-size-sm)' }}>
          {actionMsg.text}
        </p>
      )}

      <h2 style={{ fontSize: 'var(--ms-font-size-sm)', fontWeight: 'var(--ms-font-weight-semibold)', margin: '0 0 var(--ms-space-2)' }}>
        Pending approval
      </h2>
      {pendingError && (
        <p role="alert" style={{ display: 'flex', alignItems: 'center', gap: 'var(--ms-space-2)' }}>
          {pendingError} <Button size="sm" onClick={fetchPending}>Retry</Button>
        </p>
      )}
      {pending.length === 0 ? (
        <p role="status" style={{ color: 'var(--ms-color-text-muted)', fontSize: 'var(--ms-font-size-sm)' }}>No pending devices</p>
      ) : (
        <Table>
          <THead>
            <TR>
              <TH>Device</TH>
              <TH>Public key</TH>
              <TH>First seen</TH>
              <TH>Name (optional)</TH>
              <TH style={{ textAlign: 'right' }}>Actions</TH>
            </TR>
          </THead>
          <TBody>
            {pending.map((p) => (
              <TR key={p.device_id}>
                <TD><b style={monoStyle}>{p.device_id}</b></TD>
                <TD><span style={monoStyle}>{p.public_key_short ?? p.public_key?.slice(0, 12) ?? '—'}</span></TD>
                <TD>{fmtAgo(p.first_seen_ms)}</TD>
                <TD>
                  <Input
                    aria-label={`Name for ${p.device_id}`}
                    placeholder="Name (optional)"
                    value={pendingNames[p.device_id] ?? ''}
                    onChange={(e) => setPendingNames((prev) => ({ ...prev, [p.device_id]: e.target.value }))}
                  />
                </TD>
                <TD>
                  <span style={{ display: 'flex', justifyContent: 'flex-end' }}>
                    <Button size="sm" variant="primary" disabled={pendingBusy === p.device_id} disabledReason="Approving…" onClick={() => handleApprove(p.device_id)}>
                      Approve
                    </Button>
                  </span>
                </TD>
              </TR>
            ))}
          </TBody>
        </Table>
      )}

      <h2 style={{ fontSize: 'var(--ms-font-size-sm)', fontWeight: 'var(--ms-font-weight-semibold)', margin: 'var(--ms-space-4) 0 var(--ms-space-2)' }}>
        Enroll tokens
      </h2>
      <p role="note" style={{ color: 'var(--ms-color-text-tertiary)', fontSize: 'var(--ms-font-size-xs)', margin: '0 0 var(--ms-space-2)' }}>
        Issue single or batch tokens (1–50, TTL 1h–7d, optional pre-bound device). Plaintext is shown once; hand it to the host via <code>mediaservo-host enroll --token-file &lt;file&gt;</code> or stdin (never argv). Host key rotation uses <code>mediaservo-host identity rotate-key</code>.
      </p>
      <div style={{ display: 'flex', gap: 'var(--ms-space-2)', flexWrap: 'wrap', alignItems: 'flex-end', marginBottom: 'var(--ms-space-2)' }}>
        <Input label="Count (1–50)" id="enroll-count" type="number" value={issueCount} onChange={(e) => setIssueCount(e.target.value)} style={{ width: 110 }} />
        <label style={{ display: 'flex', flexDirection: 'column', gap: 4, fontSize: 'var(--ms-font-size-xs)' }}>
          TTL
          <select aria-label="Token TTL" value={issueTtl} onChange={(e) => setIssueTtl(e.target.value)}
            style={{ height: 'var(--ms-control-h-md, 34px)', border: '1px solid var(--ms-color-border)', borderRadius: 'var(--ms-radius-sm)', background: 'var(--ms-color-surface)', color: 'var(--ms-color-text)', padding: '0 var(--ms-space-2)' }}>
            <option value="3600">1 hour</option>
            <option value="21600">6 hours</option>
            <option value="86400">24 hours</option>
            <option value="259200">3 days</option>
            <option value="604800">7 days</option>
          </select>
        </label>
        <Input label="Bound device (optional)" id="enroll-bound" value={issueBound} onChange={(e) => setIssueBound(e.target.value)} placeholder="ms-0a1b2c3d4e5f" style={{ width: 200 }} />
        <Input label="Label (optional)" id="enroll-label" value={issueLabel} onChange={(e) => setIssueLabel(e.target.value)} placeholder="truck-7 batch" style={{ width: 180 }} />
        <Button variant="primary" disabled={issueBusy} disabledReason="Issuing…" onClick={handleIssue}>
          <Plus size={12} /> {issueBusy ? 'Issuing...' : 'Issue token(s)'}
        </Button>
      </div>
      {issueError && <p role="alert" style={{ color: 'var(--ms-color-danger)', fontSize: 'var(--ms-font-size-sm)' }}>{issueError}</p>}
      {tokensError && (
        <p role="alert" style={{ display: 'flex', alignItems: 'center', gap: 'var(--ms-space-2)' }}>
          {tokensError} <Button size="sm" onClick={fetchTokens}>Retry</Button>
        </p>
      )}
      {tokens.length === 0 ? (
        <p role="status" style={{ color: 'var(--ms-color-text-muted)', fontSize: 'var(--ms-font-size-sm)' }}>No enrollment tokens</p>
      ) : (
        <Table>
          <THead>
            <TR>
              <TH>Prefix</TH>
              <TH>Status</TH>
              <TH>Bound device</TH>
              <TH>Label</TH>
              <TH>Expires</TH>
              <TH>Used</TH>
              <TH style={{ textAlign: 'right' }}>Actions</TH>
            </TR>
          </THead>
          <TBody>
            {tokens.map((t) => (
              <TR key={t.prefix}>
                <TD><b style={monoStyle}>{t.prefix}</b></TD>
                <TD>{t.status}</TD>
                <TD>{t.bound_device_id ?? '—'}</TD>
                <TD>{t.label ?? '—'}</TD>
                <TD>{utc(t.expires_at)}</TD>
                <TD>{t.used_at ? `${utc(t.used_at)}${t.used_by_device_id ? ` · ${t.used_by_device_id}` : ''}` : '—'}</TD>
                <TD>
                  <span style={{ display: 'flex', justifyContent: 'flex-end' }}>
                    <Button
                      size="sm"
                      variant="danger"
                      disabled={t.status !== 'unused' || revokingToken === t.prefix}
                      disabledReason={t.status !== 'unused' ? `Token is ${t.status}` : 'Revoking…'}
                      onClick={() => handleRevokeToken(t.prefix)}
                    >
                      Revoke
                    </Button>
                  </span>
                </TD>
              </TR>
            ))}
          </TBody>
        </Table>
      )}

      <div role="radiogroup" aria-label="Device lens" style={{ display: 'flex', gap: 'var(--ms-space-1)', margin: 'var(--ms-space-4) 0 var(--ms-space-2)' }}>
        {(['all', 'fleet'] as const).map((l) => (
          <button
            key={l}
            role="radio"
            aria-checked={lens === l}
            tabIndex={lens === l ? 0 : -1}
            onClick={() => setLens(l)}
            onKeyDown={(e) => {
              if (e.key === 'ArrowRight' || e.key === 'ArrowLeft') {
                e.preventDefault();
                setLens(lens === 'all' ? 'fleet' : 'all');
              }
            }}
            style={{
              height: 'var(--ms-control-h-md)',
              padding: '0 var(--ms-space-3)',
              border: '1px solid var(--ms-color-border)',
              borderRadius: 'var(--ms-radius-sm)',
              background: lens === l ? 'var(--ms-color-primary)' : 'var(--ms-color-surface)',
              color: lens === l ? 'var(--ms-color-text-inverse)' : 'var(--ms-color-text-secondary)',
              fontSize: 'var(--ms-font-size-xs)',
              cursor: 'pointer',
            }}
          >
            {l === 'all' ? 'All devices' : 'Fleet'}
          </button>
        ))}
      </div>
      {lens === 'fleet' && (
        <div style={{ display: 'grid', gridTemplateColumns: 'repeat(5, minmax(0, 1fr))', gap: 'var(--ms-space-3)', marginBottom: 'var(--ms-space-3)' }}>
          {strip.map((s) => (
            <div key={s.k} style={{ background: 'var(--ms-color-surface)', border: '1px solid var(--ms-color-border)', borderRadius: 'var(--ms-radius-md)', padding: 'var(--ms-space-2) var(--ms-space-3)' }}>
              <div style={{ fontSize: 'var(--ms-font-size-xs)', color: 'var(--ms-color-text-tertiary)' }}>{s.k}</div>
              <div style={{ fontSize: 'var(--ms-font-size-md)', fontWeight: 'var(--ms-font-weight-semibold)', color: s.c ?? 'var(--ms-color-text)' }}>{s.v}</div>
            </div>
          ))}
        </div>
      )}

      <h2 style={{ fontSize: 'var(--ms-font-size-sm)', fontWeight: 'var(--ms-font-weight-semibold)', margin: '0 0 var(--ms-space-2)' }}>
        Registered devices
      </h2>
      <div role="group" aria-label="Filter by status" style={{ display: 'flex', gap: 'var(--ms-space-1)', marginBottom: 'var(--ms-space-2)' }}>
        {STATUS_FILTERS.map((s) => (
          <button
            key={s}
            aria-pressed={statusFilter === s}
            onClick={() => setStatusFilter(s)}
            style={{
              padding: '2px var(--ms-space-2)',
              border: '1px solid var(--ms-color-border)',
              borderRadius: 'var(--ms-radius-full)',
              background: statusFilter === s ? 'var(--ms-color-primary-soft)' : 'var(--ms-color-surface)',
              color: 'var(--ms-color-text-secondary)',
              fontSize: 'var(--ms-font-size-xs)',
              cursor: 'pointer',
            }}
          >
            {s}
          </button>
        ))}
      </div>
      {error && <p role="alert">{error}</p>}
      {devices.length === 0 ? (
        <p role="status" style={{ color: 'var(--ms-color-text-muted)', fontSize: 'var(--ms-font-size-sm)' }}>No devices registered</p>
      ) : (
        <Table>
          <THead>
            <TR>
              <TH>Device</TH>
              <TH>Status</TH>
              <TH>Name</TH>
              <TH>Last IP</TH>
              {lens === 'fleet' && <TH>Telemetry</TH>}
              <TH style={{ textAlign: 'right' }}>Actions</TH>
            </TR>
          </THead>
          <TBody>
            {lensRows.map((d) => {
              const t = telemetrySummary(reports, d.device_id);
              const reportHit = reports.find((r) => r.room_id === d.device_id);
              const dup = d.name && (duplicateNames.get(d.name.trim().toLowerCase()) ?? 0) > 1;
              return (
                <TR key={d.device_id}>
                  <TD><b style={monoStyle}>{d.device_id}</b></TD>
                  <TD>{d.status}</TD>
                  <TD>
                    {d.name ?? '—'}
                    {dup && <span title="Another device uses this name" style={{ marginLeft: 4, color: 'var(--ms-color-warning)' }}><AlertTriangle size={12} /></span>}
                    {d.name_source && <span style={{ marginLeft: 6, fontSize: 'var(--ms-font-size-xs)', color: 'var(--ms-color-text-tertiary)' }}>({d.name_source})</span>}
                  </TD>
                  <TD><span style={monoStyle}>{d.last_ip ?? '—'}</span></TD>
                  {lens === 'fleet' && (
                    <TD>
                      {t ? (
                        <span style={{ fontSize: 'var(--ms-font-size-xs)', color: t.signal === 'ok' ? 'var(--ms-color-text-secondary)' : 'var(--ms-color-danger)' }}>
                          {t.signal === 'ok' ? 'signal ok' : 'signal lost'} · {t.stalled} stalled · {t.down} down
                        </span>
                      ) : (
                        <span style={{ fontSize: 'var(--ms-font-size-xs)', color: 'var(--ms-color-text-muted)' }}>no telemetry</span>
                      )}
                      {reportHit && reportHit.report.topics.map((tp) => {
                        const cam = cameraStatusLabel(tp, reportHit.report.last_apply_error);
                        return (
                          <div key={tp.topic} style={{ fontSize: 'var(--ms-font-size-xs)', color: cam.tone === 'bad' ? 'var(--ms-color-danger)' : cam.tone === 'warn' ? 'var(--ms-color-warning)' : 'var(--ms-color-text-secondary)' }}>
                            {tp.topic}: {cam.text}
                          </div>
                        );
                      })}
                      {reportHit?.report.last_apply_error && reportHit.report.topics.length === 0 && (
                        <div style={{ fontSize: 'var(--ms-font-size-xs)', color: 'var(--ms-color-danger)' }}>
                          blocked(config): {reportHit.report.last_apply_error}
                        </div>
                      )}
                    </TD>
                  )}
                  <TD>
                    <span style={{ display: 'flex', gap: 'var(--ms-space-2)', justifyContent: 'flex-end' }}>
                      <Button size="sm" onClick={() => openDrawer(d)}>Open</Button>
                      {d.status === 'revoked' ? (
                        <Button size="sm" disabled={busy === d.device_id} disabledReason="Restoring…" onClick={() => handleRestore(d)}>Restore</Button>
                      ) : (
                        <Button size="sm" variant="danger" disabled={busy === d.device_id} disabledReason="Working…" onClick={() => setRevoking(d)}>Revoke</Button>
                      )}
                    </span>
                  </TD>
                </TR>
              );
            })}
            {lensRows.length === 0 && (
              <TR>
                <TD colSpan={lens === 'fleet' ? 6 : 5}>
                  <span style={{ color: 'var(--ms-color-text-muted)' }}>
                    {lens === 'fleet' ? 'No fleet devices with telemetry.' : 'No devices match.'}
                  </span>
                </TD>
              </TR>
            )}
          </TBody>
        </Table>
      )}

      {selected && (
        <>
          <div className="nav-scrim" style={{ zIndex: 70 }} onClick={() => setSelected(null)} aria-hidden="true" />
          <aside
            role="dialog"
            aria-label={`Device ${selected.device_id}`}
            style={{
              position: 'fixed', top: 0, right: 0, bottom: 0, width: 'min(480px, 100vw)', overflowY: 'auto',
              background: 'var(--ms-color-surface)', borderLeft: '1px solid var(--ms-color-border)', boxShadow: 'var(--ms-shadow-2)', zIndex: 80,
              padding: 'var(--ms-space-4)',
            }}
          >
            <div style={{ display: 'flex', alignItems: 'center', gap: 'var(--ms-space-2)' }}>
              <h2 style={{ margin: 0, fontSize: 'var(--ms-font-size-md)', ...monoStyle }}>{selected.device_id}</h2>
              <span style={{ flex: 1 }} />
              <Button size="sm" onClick={() => setSelected(null)}>Close</Button>
            </div>

            <h3 style={{ fontSize: 'var(--ms-font-size-sm)', margin: 'var(--ms-space-4) 0 var(--ms-space-2)' }}>Overview</h3>
            <dl style={{ display: 'grid', gridTemplateColumns: 'max-content 1fr', gap: '4px var(--ms-space-3)', fontSize: 'var(--ms-font-size-sm)', margin: 0 }}>
              <dt style={{ color: 'var(--ms-color-text-tertiary)' }}>Status</dt><dd style={{ margin: 0 }}>{selected.status}</dd>
              <dt style={{ color: 'var(--ms-color-text-tertiary)' }}>Name</dt><dd style={{ margin: 0 }}>{selected.name ?? '—'}{selected.name_source ? ` (${selected.name_source})` : ''}</dd>
              <dt style={{ color: 'var(--ms-color-text-tertiary)' }}>Note</dt><dd style={{ margin: 0 }}>{selected.note ? <span style={{ color: 'var(--ms-color-text-tertiary)' }}>({selected.note_source ?? 'note'})</span> : null} {selected.note || '—'}</dd>
              <dt style={{ color: 'var(--ms-color-text-tertiary)' }}>First seen</dt><dd style={{ margin: 0 }}>{selected.first_seen_ms ? `${utc(Math.floor(selected.first_seen_ms / 1000))} (${fmtAgo(selected.first_seen_ms)})` : '—'}</dd>
              <dt style={{ color: 'var(--ms-color-text-tertiary)' }}>Last IP</dt><dd style={{ margin: 0, ...monoStyle }}>{selected.last_ip ?? '—'}</dd>
              <dt style={{ color: 'var(--ms-color-text-tertiary)' }}>Inventory (read-only)</dt>
              <dd style={{ margin: 0 }}>
                {selected.inventory
                  ? [selected.inventory.serial, selected.inventory.model, selected.inventory.os, ...(selected.inventory.macs ?? [])].filter(Boolean).join(' · ') || '—'
                  : '—'}
              </dd>
            </dl>

            <h3 style={{ fontSize: 'var(--ms-font-size-sm)', margin: 'var(--ms-space-4) 0 var(--ms-space-2)' }}>Identity &amp; labels</h3>
            {selectedDuplicate && (
              <p role="alert" style={{ color: 'var(--ms-color-warning)', fontSize: 'var(--ms-font-size-xs)' }}>
                <AlertTriangle size={12} /> Another device already uses this name — names are labels, not unique identifiers.
              </p>
            )}
            <div style={{ display: 'flex', flexDirection: 'column', gap: 'var(--ms-space-2)' }}>
              <Input label="Name" id="dev-name" value={editName} onChange={(e) => setEditName(e.target.value)} placeholder="1–32 chars" />
              <Input label="Note" id="dev-note" value={editNote} onChange={(e) => setEditNote(e.target.value)} placeholder="0–500 chars" />
              <div>
                <span style={{ fontSize: 'var(--ms-font-size-xs)', color: 'var(--ms-color-text-tertiary)' }}>Labels (key = value; keys [a-z0-9._-], max 16)</span>
                {editLabels.map((row, i) => (
                  <div key={i} style={{ display: 'flex', gap: 'var(--ms-space-1)', marginTop: 'var(--ms-space-1)' }}>
                    <Input aria-label={`Label key ${i + 1}`} placeholder="key" value={row.key} onChange={(e) => setEditLabels((prev) => prev.map((r, j) => (j === i ? { ...r, key: e.target.value } : r)))} />
                    <Input aria-label={`Label value ${i + 1}`} placeholder="value" value={row.value} onChange={(e) => setEditLabels((prev) => prev.map((r, j) => (j === i ? { ...r, value: e.target.value } : r)))} />
                    <Button size="sm" onClick={() => setEditLabels((prev) => prev.filter((_, j) => j !== i))}>Remove</Button>
                  </div>
                ))}
                <Button size="sm" style={{ marginTop: 'var(--ms-space-1)' }} onClick={() => setEditLabels((prev) => [...prev, { key: '', value: '' }])}>Add label</Button>
              </div>
              {saveError && <p role="alert" style={{ color: 'var(--ms-color-danger)', fontSize: 'var(--ms-font-size-sm)', margin: 0 }}>{saveError}</p>}
              <div style={{ display: 'flex', gap: 'var(--ms-space-2)' }}>
                <Button variant="primary" disabled={saving} disabledReason="Saving…" onClick={handleSave}>{saving ? 'Saving...' : 'Save changes'}</Button>
                <Button onClick={() => { setEditName(selected.name ?? ''); setEditNote(selected.note ?? ''); setEditLabels(labelsToRows(selected.labels ?? {})); setSaveError(null); }}>Reset</Button>
              </div>
            </div>

            <h3 style={{ fontSize: 'var(--ms-font-size-sm)', margin: 'var(--ms-space-4) 0 var(--ms-space-2)' }}>Credentials &amp; sessions</h3>
            <p style={{ fontSize: 'var(--ms-font-size-sm)', margin: '0 0 var(--ms-space-2)' }}>
              Public key: <span style={monoStyle}>{selected.public_key ? `${selected.public_key.slice(0, 28)}${selected.public_key.length > 28 ? '…' : ''}` : '— (awaiting enrollment)'}</span>
            </p>
            <ul style={{ fontSize: 'var(--ms-font-size-xs)', color: 'var(--ms-color-text-tertiary)', paddingLeft: 18, margin: '0 0 var(--ms-space-2)' }}>
              <li>Revoke/reset immediately disconnect active server-side WS/SFU/signaling sessions.</li>
              <li>Local FrameBus/link tokens are not revoked remotely — residual risk mitigated by short TTL/rotation.</li>
              <li>Key rotation on host: <code>mediaservo-host identity rotate-key</code>, then re-enroll with the one-time token.</li>
            </ul>
            <div style={{ display: 'flex', gap: 'var(--ms-space-2)', flexWrap: 'wrap' }}>
              <Button size="sm" disabled={busy === selected.device_id} disabledReason="Working…" onClick={() => setResetting(selected)}>Reset key</Button>
              {selected.status === 'revoked' ? (
                <Button size="sm" disabled={busy === selected.device_id} disabledReason="Restoring…" onClick={() => handleRestore(selected)}>Restore</Button>
              ) : (
                <Button size="sm" variant="danger" disabled={busy === selected.device_id} disabledReason="Working…" onClick={() => setRevoking(selected)}>Revoke</Button>
              )}
            </div>
          </aside>
        </>
      )}

      {revoking && (
        <Confirm
          open
          title={`Revoke ${revoking.device_id}?`}
          message={REVOKE_SEMANTICS}
          confirmLabel="Revoke"
          tone="danger"
          onConfirm={handleRevoke}
          onCancel={() => setRevoking(null)}
        />
      )}

      {resetting && (
        <Confirm
          open
          title={`Reset key for ${resetting.device_id}?`}
          message={RESET_KEY_SEMANTICS}
          confirmLabel="Reset key"
          tone="danger"
          onConfirm={handleResetKey}
          onCancel={() => setResetting(null)}
        />
      )}

      {issued && (
        <Modal
          open
          title={issued.count === 1 ? 'One-time enrollment token' : `${issued.count} one-time enrollment tokens`}
          onClose={requestCloseIssued}
          actions={
            <>
              <Button onClick={copyIssued}>{issuedSaved ? <><Check size={12} /> Copied</> : <><Copy size={12} /> Copy CSV</>}</Button>
              <Button onClick={downloadIssued}><Download size={12} /> Download CSV</Button>
              <Button variant="primary" onClick={requestCloseIssued}>Done</Button>
            </>
          }
        >
          <p role="alert" style={{ color: 'var(--ms-color-warning)', fontSize: 'var(--ms-font-size-sm)' }}>
            <AlertTriangle size={14} /> Plaintext tokens are shown only once — copy or download the CSV before closing.
          </p>
          <textarea
            readOnly
            value={issued.tokens.map((t) => `${t.prefix}.${t.token}`).join('\n')}
            rows={Math.min(8, Math.max(2, issued.tokens.length))}
            onFocus={(e) => e.target.select()}
            aria-label="One-time enrollment tokens"
            style={{
              width: '100%', ...monoStyle, fontSize: 'var(--ms-font-size-xs)', padding: 'var(--ms-space-2)',
              border: '1px solid var(--ms-color-border)', borderRadius: 'var(--ms-radius-sm)',
              background: 'var(--ms-color-surface-subtle)', color: 'var(--ms-color-text)', resize: 'vertical',
            }}
          />
          <p style={{ fontSize: 'var(--ms-font-size-xs)', color: 'var(--ms-color-text-tertiary)', margin: 'var(--ms-space-2) 0 0' }}>
            Deliver via <code>mediaservo-host enroll --token-file &lt;file&gt;</code> or stdin (file 0600, not argv). Expires: {utc(issued.tokens[0]?.expires_at)}.
          </p>
        </Modal>
      )}

      {issuedDiscardOpen && (
        <Confirm
          open
          title="Discard the one-time token(s)?"
          message="They were not saved. Closing loses them forever — issue new tokens or reset the device key later."
          confirmLabel="Discard"
          tone="danger"
          onConfirm={() => { setIssuedDiscardOpen(false); setIssued(null); }}
          onCancel={() => setIssuedDiscardOpen(false)}
        />
      )}

      <div style={{ marginTop: 'var(--ms-space-6)' }}>
        <ActiveDevices />
      </div>
    </section>
  );
}
