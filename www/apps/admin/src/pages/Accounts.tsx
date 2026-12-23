// M6 / UI-2 (A): fixed 4-role account editor with capability summary and
// searchable device multi-select. Roles/capabilities come from the single
// @mediaservo/client ROLE_CAPABILITIES source (mirrors server roles.rs).
import { useCallback, useEffect, useMemo, useState } from 'react';
import {
  Button,
  Combobox,
  Confirm,
  Field,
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
  ROLE_CAPABILITIES,
  getAdminAccounts,
  getAdminDevices,
  getAccountSessions,
  revokeAccountSession,
  revokeAllAccountSessions,
  createAccount,
  updateAccount,
  deleteAccount,
  getUsername,
  type AccountSessionView,
  type AccountRole,
  type AdminAccount,
  type AdminDevice,
} from '../api/client';
import { Plus } from 'lucide-react';
import { DeviceScopePicker, RoleCapabilityPanel } from '../components/RoleScope';

const ROLE_OPTIONS = ROLE_CAPABILITIES.map((r) => ({ value: r.role, label: r.role }));

const chipStyle = {
  display: 'inline-block',
  padding: '0 var(--ms-space-2)',
  border: '1px solid var(--ms-color-border)',
  borderRadius: 'var(--ms-radius-full)',
  fontSize: 'var(--ms-font-size-xs)',
  color: 'var(--ms-color-text-secondary)',
} as const;

const monoStyle = { fontFamily: 'var(--ms-font-family-mono)' } as const;

type SessionsTarget = { username: string } | null;

export default function Accounts() {
  const [accounts, setAccounts] = useState<AdminAccount[]>([]);
  const [knownDevices, setKnownDevices] = useState<AdminDevice[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [actionMsg, setActionMsg] = useState<{ type: 'success' | 'error'; text: string } | null>(null);
  const [query, setQuery] = useState('');
  const currentUsername = getUsername();

  // create modal
  const [createOpen, setCreateOpen] = useState(false);
  const [createUsername, setCreateUsername] = useState('');
  const [createPassword, setCreatePassword] = useState('');
  const [createRole, setCreateRole] = useState<AccountRole>('viewer');
  const [createVehicles, setCreateVehicles] = useState<string[]>([]);
  const [createError, setCreateError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  // edit modal + confirm
  const [editing, setEditing] = useState<AdminAccount | null>(null);
  const [editRole, setEditRole] = useState<AccountRole>('viewer');
  const [editVehicles, setEditVehicles] = useState<string[]>([]);
  const [editPassword, setEditPassword] = useState('');
  const [editError, setEditError] = useState<string | null>(null);
  const [confirmSave, setConfirmSave] = useState(false);

  // delete confirm
  const [deleting, setDeleting] = useState<AdminAccount | null>(null);

  // sessions modal
  const [sessionsFor, setSessionsFor] = useState<SessionsTarget>(null);
  const [sessions, setSessions] = useState<AccountSessionView[]>([]);
  const [sessionsError, setSessionsError] = useState<string | null>(null);
  const [sessionsLoading, setSessionsLoading] = useState(false);

  const fetchAccounts = useCallback(async () => {
    try {
      const data = await getAdminAccounts();
      setAccounts(data.accounts);
      setError(null);
    } catch (e) {
      setError(e instanceof Error ? e.message : 'Failed to fetch accounts');
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => { fetchAccounts(); }, [fetchAccounts]);
  useEffect(() => {
    getAdminDevices().then((d) => setKnownDevices(d.devices)).catch(() => { /* picker falls back to manual entry */ });
  }, []);

  const adminCount = useMemo(() => accounts.filter((a) => a.role === 'admin').length, [accounts]);

  const openCreate = () => {
    setCreateOpen(true);
    setCreateUsername('');
    setCreatePassword('');
    setCreateRole('viewer');
    setCreateVehicles([]);
    setCreateError(null);
  };

  const handleCreate = async () => {
    const username = createUsername.trim();
    if (!username || !createPassword) { setCreateError('Username and password are required'); return; }
    if (saving) return;
    setSaving(true);
    setCreateError(null);
    try {
      const resp = await createAccount(username, createPassword, createRole, createRole === 'admin' || createRole === 'dispatcher' ? [] : createVehicles);
      setCreateOpen(false);
      setActionMsg({ type: 'success', text: `Account ${resp.created} created` });
      fetchAccounts();
    } catch (e) {
      setCreateError(e instanceof Error ? e.message : 'Create failed');
    } finally {
      setSaving(false);
    }
  };

  const openEdit = (acc: AdminAccount) => {
    setEditing(acc);
    setEditRole(acc.role as AccountRole);
    setEditVehicles(acc.vehicles);
    setEditPassword('');
    setEditError(null);
    setConfirmSave(false);
  };

  const editChanges = useMemo(() => {
    if (!editing) return [] as string[];
    const changes: string[] = [];
    if (editRole !== editing.role) changes.push(`role ${editing.role} → ${editRole}`);
    if (JSON.stringify([...editVehicles].sort()) !== JSON.stringify([...editing.vehicles].sort())) changes.push('device scope');
    if (editPassword.trim()) changes.push('password reset');
    return changes;
  }, [editing, editRole, editVehicles, editPassword]);

  const handleUpdate = async () => {
    if (!editing || saving) return;
    setSaving(true);
    setEditError(null);
    try {
      const patch: { role?: string; vehicles?: string[]; new_password?: string } = {
        role: editRole,
        vehicles: editRole === 'admin' || editRole === 'dispatcher' ? [] : editVehicles,
      };
      if (editPassword.trim()) patch.new_password = editPassword;
      const resp = await updateAccount(editing.username, patch);
      setEditing(null);
      setConfirmSave(false);
      setActionMsg({ type: 'success', text: `Account ${resp.updated} updated` });
      fetchAccounts();
    } catch (e) {
      setEditError(e instanceof Error ? e.message : 'Update failed');
      setConfirmSave(false);
    } finally {
      setSaving(false);
    }
  };

  const handleDelete = async () => {
    if (!deleting) return;
    const username = deleting.username;
    try {
      const resp = await deleteAccount(username);
      setActionMsg({ type: 'success', text: `Account ${resp.deleted} deleted` });
      setDeleting(null);
      fetchAccounts();
    } catch (e) {
      setActionMsg({ type: 'error', text: e instanceof Error ? e.message : 'Delete failed' });
      setDeleting(null);
    }
  };

  const loadSessions = useCallback(async (username: string) => {
    setSessionsLoading(true);
    setSessionsError(null);
    try {
      const data = await getAccountSessions(username);
      setSessions(data.sessions);
    } catch (e) {
      setSessionsError(e instanceof Error ? e.message : 'Failed to load sessions');
      setSessions([]);
    } finally {
      setSessionsLoading(false);
    }
  }, []);

  const openSessions = (username: string) => {
    setSessionsFor({ username });
    setSessions([]);
    loadSessions(username);
  };

  const revokeSession = async (jti: string) => {
    if (!sessionsFor) return;
    try {
      await revokeAccountSession(sessionsFor.username, jti);
      await loadSessions(sessionsFor.username);
    } catch (e) {
      setSessionsError(e instanceof Error ? e.message : 'Revoke failed');
    }
  };

  const revokeAll = async () => {
    if (!sessionsFor) return;
    try {
      await revokeAllAccountSessions(sessionsFor.username);
      await loadSessions(sessionsFor.username);
    } catch (e) {
      setSessionsError(e instanceof Error ? e.message : 'Revoke failed');
    }
  };

  const q = query.trim().toLowerCase();
  const rows = accounts.filter((a) => !q || `${a.username}${a.role}${a.vehicles.join(',')}`.toLowerCase().includes(q));

  return (
    <section>
      <div style={{ display: 'flex', alignItems: 'center', gap: 'var(--ms-space-3)' }}>
        <h1 style={{ margin: 0 }}>Accounts</h1>
        <span style={{ flex: 1 }} />
        <Input
          placeholder="Search accounts…"
          aria-label="Search accounts"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          style={{ flex: '0 0 220px' }}
        />
        <Button variant="primary" onClick={openCreate}><Plus size={12} /> New account</Button>
      </div>
      <p role="note" style={{ color: 'var(--ms-color-text-muted)', fontSize: 'var(--ms-font-size-sm)', margin: 'var(--ms-space-2) 0 var(--ms-space-3)' }}>
        Account management · fixed 4 roles, device scope, password reset and active sessions. Role/scope/password changes disconnect active sessions immediately.
      </p>

      {actionMsg && (
        <p role={actionMsg.type === 'success' ? 'status' : 'alert'}
          style={{ color: actionMsg.type === 'success' ? 'var(--ms-color-success)' : 'var(--ms-color-danger)', fontSize: 'var(--ms-font-size-sm)' }}>
          {actionMsg.text}
        </p>
      )}
      {error && (
        <p role="alert" style={{ display: 'flex', alignItems: 'center', gap: 'var(--ms-space-2)' }}>
          {error} <Button size="sm" onClick={fetchAccounts}>Retry</Button>
        </p>
      )}
      {loading && <p role="status" style={{ marginTop: 'var(--ms-space-3)' }}>Loading accounts…</p>}

      {!loading && accounts.length === 0 && !error && (
        <p role="status" style={{ marginTop: 'var(--ms-space-3)' }}>No accounts yet — create the first cockpit account.</p>
      )}

      {!loading && accounts.length > 0 && (
        <Table>
          <THead>
            <TR>
              <TH>Username</TH>
              <TH>Role</TH>
              <TH>Device scope</TH>
              <TH style={{ textAlign: 'right' }}>Actions</TH>
            </TR>
          </THead>
          <TBody>
            {rows.map((acc) => {
              const isSelf = acc.username === currentUsername;
              const isLastAdmin = acc.role === 'admin' && adminCount <= 1;
              return (
                <TR key={acc.username}>
                  <TD><b style={monoStyle}>{acc.username}</b></TD>
                  <TD><span style={chipStyle}>{acc.role}</span></TD>
                  <TD>
                    {acc.role === 'admin' || acc.role === 'dispatcher' ? (
                      <span style={{ color: 'var(--ms-color-text-tertiary)' }}>— (all devices)</span>
                    ) : acc.vehicles.length > 0 ? (
                      <span style={{ display: 'flex', gap: 'var(--ms-space-1)', flexWrap: 'wrap' }}>
                        {acc.vehicles.map((v) => <span key={v} style={chipStyle}>{v}</span>)}
                      </span>
                    ) : (
                      <span style={chipStyle}>no devices</span>
                    )}
                  </TD>
                  <TD>
                    <span style={{ display: 'flex', gap: 'var(--ms-space-2)', justifyContent: 'flex-end', flexWrap: 'wrap' }}>
                      <Button size="sm" onClick={() => openSessions(acc.username)}>Sessions</Button>
                      <Button size="sm" onClick={() => openEdit(acc)}>Edit</Button>
                      <Button
                        size="sm"
                        variant="danger"
                        disabled={isSelf || isLastAdmin}
                        disabledReason={isSelf ? 'Cannot delete the account you are logged in as' : 'Cannot delete the last admin'}
                        onClick={() => setDeleting(acc)}
                      >
                        Delete
                      </Button>
                    </span>
                  </TD>
                </TR>
              );
            })}
            {rows.length === 0 && (
              <TR>
                <TD colSpan={4}>
                  <span style={{ color: 'var(--ms-color-text-muted)' }}>No accounts match.</span>
                </TD>
              </TR>
            )}
          </TBody>
        </Table>
      )}

      {deleting && (
        <Confirm
          open
          title={`Delete ${deleting.username}?`}
          message="The account loses access immediately and its active WS/SFU/signaling sessions are disconnected. This cannot be undone."
          confirmLabel="Delete"
          tone="danger"
          onConfirm={handleDelete}
          onCancel={() => setDeleting(null)}
        />
      )}

      {createOpen && (
        <Modal
          open
          title="New account"
          onClose={() => setCreateOpen(false)}
          actions={
            <>
              <Button onClick={() => setCreateOpen(false)}>Cancel</Button>
              <Button variant="primary" disabled={saving} disabledReason="Saving…" onClick={handleCreate}>
                {saving ? 'Creating...' : 'Create'}
              </Button>
            </>
          }
        >
          <Input label="Username" id="acc-username" value={createUsername} onChange={(e) => setCreateUsername(e.target.value)} placeholder="operator-01" />
          <Input label="Password" id="acc-password" type="password" value={createPassword} onChange={(e) => setCreatePassword(e.target.value)} hint="12–256 characters" />
          <Field label="Role" htmlFor="acc-role">
            <Combobox id="acc-role" options={ROLE_OPTIONS} value={createRole} onChange={(v) => setCreateRole(v as AccountRole)} aria-label="Role" />
          </Field>
          <RoleCapabilityPanel role={createRole} />
          <DeviceScopePicker role={createRole} selected={createVehicles} knownDevices={knownDevices} onChange={setCreateVehicles} idPrefix="create" />
          {createError && <p role="alert">{createError}</p>}
        </Modal>
      )}

      {editing && !confirmSave && (
        <Modal
          open
          title={`Edit ${editing.username}`}
          onClose={() => setEditing(null)}
          actions={
            <>
              <Button onClick={() => setEditing(null)}>Cancel</Button>
              <Button variant="primary" disabled={saving} disabledReason="Saving…" onClick={() => { if (editChanges.length > 0) setConfirmSave(true); else handleUpdate(); }}>
                {saving ? 'Saving...' : 'Save'}
              </Button>
            </>
          }
        >
          {editing.username === currentUsername && (
            <p role="note" style={{ fontSize: 'var(--ms-font-size-xs)', color: 'var(--ms-color-text-tertiary)' }}>
              You cannot change your own role; use another admin account.
            </p>
          )}
          {editing.role === 'admin' && adminCount <= 1 && (
            <p role="note" style={{ fontSize: 'var(--ms-font-size-xs)', color: 'var(--ms-color-warning)' }}>
              Last admin: role demotion is blocked until another admin exists.
            </p>
          )}
          <Field label="Role" htmlFor="edit-role">
            <Combobox id="edit-role" options={ROLE_OPTIONS} value={editRole} onChange={(v) => setEditRole(v as AccountRole)} aria-label="Role" disabled={editing.username === currentUsername || (editing.role === 'admin' && adminCount <= 1)} />
          </Field>
          <RoleCapabilityPanel role={editRole} />
          <DeviceScopePicker role={editRole} selected={editVehicles} knownDevices={knownDevices} onChange={setEditVehicles} idPrefix="edit" />
          <Input label="Reset password (optional)" id="edit-password" type="password" value={editPassword} onChange={(e) => setEditPassword(e.target.value)} placeholder="Leave blank to keep current" hint="12–256 characters" />
          {editError && <p role="alert">{editError}</p>}
        </Modal>
      )}

      {editing && confirmSave && (
        <Confirm
          open
          title={`Apply changes to ${editing.username}?`}
          message={`Changes: ${editChanges.join(', ')}. Active WebSocket/audio/video sessions for this account will be disconnected immediately.`}
          confirmLabel="Apply changes"
          tone="danger"
          onConfirm={handleUpdate}
          onCancel={() => setConfirmSave(false)}
        />
      )}

      {sessionsFor && (
        <Modal
          open
          title={`Active sessions — ${sessionsFor.username}`}
          onClose={() => setSessionsFor(null)}
          actions={
            <>
              <Button onClick={() => setSessionsFor(null)}>Close</Button>
              <Button variant="danger" disabled={sessionsFor.username === currentUsername || sessions.length === 0} disabledReason={sessionsFor.username === currentUsername ? 'Use sign out for your own session' : 'No active sessions'} onClick={revokeAll}>
                Revoke all
              </Button>
            </>
          }
        >
          {sessionsError && <p role="alert">{sessionsError}</p>}
          {sessionsLoading && <p role="status">Loading sessions…</p>}
          {!sessionsLoading && sessions.length === 0 && !sessionsError && (
            <p role="status" style={{ color: 'var(--ms-color-text-muted)' }}>No active sessions.</p>
          )}
          {sessions.length > 0 && (
            <Table>
              <THead>
                <TR><TH>Created (UTC)</TH><TH>Expires (UTC)</TH><TH>Type</TH><TH>Peers</TH><TH style={{ textAlign: 'right' }}>Action</TH></TR>
              </THead>
              <TBody>
                {sessions.map((s) => (
                  <TR key={s.jti}>
                    <TD style={monoStyle}>{new Date(s.created_at * 1000).toISOString().replace('T', ' ').slice(0, 19)}</TD>
                    <TD style={monoStyle}>{new Date(s.expires_at * 1000).toISOString().replace('T', ' ').slice(0, 19)}</TD>
                    <TD>{s.oidc ? 'oidc' : 'local'}</TD>
                    <TD>{s.peers}</TD>
                    <TD>
                      <Button size="sm" variant="danger" onClick={() => revokeSession(s.jti)}>Revoke</Button>
                    </TD>
                  </TR>
                ))}
              </TBody>
            </Table>
          )}
          <p role="note" style={{ fontSize: 'var(--ms-font-size-xs)', color: 'var(--ms-color-text-tertiary)', margin: 'var(--ms-space-2) 0 0' }}>
            Revoking a session disconnects its active WS/SFU signaling peers immediately.
          </p>
        </Modal>
      )}
    </section>
  );
}
