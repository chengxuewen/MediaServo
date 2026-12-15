// Server diagnostics Bundles page (Phase S S8 / A13-A16).
// UI name = Bundles; API domain = /api/admin/diagnostics. Lists sealed
// diagnostic slices + complete bundles; writing-in-progress status lives in
// the page header area. Downloads are ordinary anchors (no Blob fetch).
import { useCallback, useEffect, useState } from 'react';
import { Button, StatusGlyph, Table, TBody, TD, TH, THead, TR } from '@mediaservo/react';
import { getDiagnosticsStatus, listDiagnostics, type DiagItem, type DiagStatus } from '../api/client';
import { useAuth } from '../hooks/useAuth';

const fmtTime = (ms: number) => (ms ? new Date(ms).toLocaleString() : '—');
const fmtBytes = (bytes: number) => {
  if (bytes >= 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GiB`;
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MiB`;
  if (bytes >= 1024) return `${Math.round(bytes / 1024)} KiB`;
  return `${bytes} B`;
};
const kindLabel = (kind: string) => (kind === 'slice' ? 'Diagnostic slice' : kind === 'bundle' ? 'Bundle' : kind);

export default function Bundles() {
  const { isAdmin } = useAuth();
  const [items, setItems] = useState<DiagItem[] | null>(null);
  const [status, setStatus] = useState<DiagStatus | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [refreshing, setRefreshing] = useState(false);

  const refresh = useCallback(() => {
    setRefreshing(true);
    Promise.all([listDiagnostics(), getDiagnosticsStatus()])
      .then(([list, st]) => {
        setItems(list.items);
        setStatus(st);
        setError(null);
      })
      .catch((e: unknown) => setError(e instanceof Error ? e.message : String(e)))
      .finally(() => setRefreshing(false));
  }, []);

  useEffect(() => {
    refresh();
    const iv = window.setInterval(refresh, 5000);
    return () => window.clearInterval(iv);
  }, [refresh]);

  const writing = status?.writing;
  return (
    <section aria-labelledby="bundles-heading">
      <div style={{ display: 'flex', alignItems: 'center', gap: 'var(--ms-space-3)', flexWrap: 'wrap' }}>
        <h1 id="bundles-heading" style={{ margin: 0 }}>Bundles</h1>
        <StatusGlyph
          tone={status?.healthy ? 'ok' : 'off'}
          shape="ring"
          label={status?.healthy ? 'diagnostics healthy' : 'diagnostics status unavailable'}
        />
        <Button size="sm" onClick={refresh} disabled={refreshing} disabledReason="refreshing">
          {refreshing ? 'Refreshing…' : 'Refresh'}
        </Button>
      </div>
      <p role="note" style={{ color: 'var(--ms-color-text-muted)', fontSize: 'var(--ms-font-size-sm)' }}>
        Sealed diagnostic slices and complete bundles (72 h retention). Downloads are audited; a short-lived
        download ticket is issued per row. Writing state appears here; incomplete files are never listed.
      </p>
      <div role="status" aria-live="polite" className="bundles-status" data-testid="bundles-status">
        {writing?.active ? (
          <span>
            Writing: <b>{writing.name ?? writing.id ?? 'in progress'}</b>
            {typeof writing.size_bytes === 'number' ? ` · ${fmtBytes(writing.size_bytes)}` : ''}
            {writing.started_at_ms ? ` · started ${fmtTime(writing.started_at_ms)}` : ''}
          </span>
        ) : (
          <span>Writing: idle</span>
        )}
        <span style={{ marginLeft: 'var(--ms-space-3)' }}>
          Last sealed: {status?.last_sealed_at_ms ? fmtTime(status.last_sealed_at_ms) : '—'}
        </span>
      </div>
      {error && <p role="alert">{error}</p>}
      {items === null && !error && <p role="status">Loading bundles…</p>}
      {items !== null && items.length === 0 && (
        <p role="status">No sealed slices or complete bundles yet.</p>
      )}
      {items !== null && items.length > 0 && (
        <Table>
          <THead>
            <TR>
              <TH>File name</TH>
              <TH>Type</TH>
              <TH>Time range</TH>
              <TH>Size</TH>
              <TH>Status</TH>
              <TH>Download</TH>
            </TR>
          </THead>
          <TBody>
            {items.map((it) => (
              <TR key={it.id}>
                <TD><span className="mono">{it.name}</span></TD>
                <TD>{kindLabel(it.kind)}</TD>
                <TD>{fmtTime(it.time_start_ms)} – {fmtTime(it.time_end_ms)}</TD>
                <TD>{fmtBytes(it.size_bytes)}</TD>
                <TD>{it.status}</TD>
                <TD>
                  {it.can_download && isAdmin ? (
                    <a
                      className="msr-btn msr-btn--secondary msr-btn--sm"
                      href={it.download_url}
                      download={it.kind === 'bundle' ? `${it.name}.tar` : it.name}
                      aria-label={`Download ${it.name}`}
                    >
                      Download
                    </a>
                  ) : (
                    <Button
                      size="sm"
                      disabled
                      disabledReason={!isAdmin ? 'download is admin-only' : 'download not permitted for this role'}
                    >
                      Download
                    </Button>
                  )}
                </TD>
              </TR>
            ))}
          </TBody>
        </Table>
      )}
    </section>
  );
}
