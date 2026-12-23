// ── admin REST surface (consumer of the /api/admin prefix) ──
// Auth: Cookie session + in-memory CSRF (apiFetch from @mediaservo/client); no
// browser token storage. Types/auth helpers are re-exported from the single source.
import { apiFetch, clearSession, getSession } from '@mediaservo/client';
import type {
  DeviceListResponse,
  StatsResponse,
  SfuRoomsResponse,
  SfuStats,
  VehicleStatusResponse,
  AdminDeviceListResponse,
  AdminDeviceRevoked,
  PendingDeviceListResponse,
  PendingDeviceApproved,
  AdminAccountListResponse,
  AdminAccountCreated,
  AdminAccountUpdated,
  AdminAccountDeleted,
  FloorSnapshot,
  AuditListResponse,
} from '@mediaservo/client';

export * from '@mediaservo/client';
export type { AuditEventEntry, AuditListResponse } from '@mediaservo/client';

const BASE = '/api/admin';

export class ApiError extends Error {
  status: number;
  retryAfter?: number;
  constructor(message: string, status: number, retryAfter?: number) {
    super(message);
    this.name = 'ApiError';
    this.status = status;
    this.retryAfter = retryAfter;
  }
}

function statusMessage(status: number): string {
  if (status === 401) return 'Authentication required — please sign in';
  if (status === 403) return 'You do not have permission to perform this action';
  if (status === 404) return 'Not found';
  if (status === 409) return 'Conflict — the request could not be completed';
  if (status === 429) return 'Too many requests — try again later';
  if (status === 503) return 'Service unavailable — try again later';
  return `Request failed (${status})`;
}

function redirectToLogin() {
  clearSession();
  const base = window.location.pathname.startsWith('/admin') ? '/admin' : '';
  const returnTo = encodeURIComponent(window.location.pathname + window.location.search);
  window.location.href = `${base}/login?returnTo=${returnTo}`;
}

async function toApiError(res: Response): Promise<ApiError> {
  let bodyError: string | null = null;
  try {
    const j = (await res.json()) as { error?: string };
    if (j?.error) bodyError = j.error;
  } catch {
    /* non-JSON body */
  }
  const retryRaw = res.headers.get('retry-after');
  const retryAfter = retryRaw && Number.isFinite(Number(retryRaw)) ? Number(retryRaw) : undefined;
  // Backend detail is shown for 4xx business errors; 429/503 use the locked copy.
  const message = res.status === 429 || res.status === 503 || res.status === 401
    ? statusMessage(res.status)
    : (res.status === 403 ? (bodyError ?? statusMessage(res.status)) : (bodyError ?? statusMessage(res.status)));
  return new ApiError(message, res.status, retryAfter);
}

async function request<T>(path: string, opts?: RequestInit): Promise<T> {
  const headers = new Headers(opts?.headers ?? {});
  if (opts?.body !== undefined && !headers.has('Content-Type')) {
    headers.set('Content-Type', 'application/json');
  }
  const res = await apiFetch(`${BASE}${path}`, { ...opts, headers });
  if (res.status === 401) {
    // A 401 from the role gate (viewer/operator on admin REST) must not log the
    // user out; only an invalid/expired admin session self-heals to /login.
    const sess = getSession();
    if (!sess || sess.role === 'admin' || sess.role === 'dispatcher') {
      redirectToLogin();
    }
    throw await toApiError(res);
  }
  if (!res.ok) throw await toApiError(res);
  if (res.status === 204) return undefined as T;
  return res.json() as Promise<T>;
}

// API functions
export async function getDevices(): Promise<DeviceListResponse> {
  return request('/rooms');
}

export async function getStats(): Promise<StatsResponse> {
  return request('/stats');
}

// SB-3/T5 (talk-app): managed rooms drive the intercom board's room list
// (kind=talk rooms are the designated floor rooms).
export interface FloorOverrideEntry {
  max_peers?: number;
  max_queue?: number;
  hold_timeout_secs?: number;
}

export interface ManagedRoomEntry {
  id: string;
  kind: string;
  video?: boolean | null;
  /** SB-2 per-room floor limits overlay (absent = global resolution). */
  floor?: FloorOverrideEntry | null;
}

export async function listManagedRooms(): Promise<{ rooms: ManagedRoomEntry[]; count: number }> {
  return request('/managed-rooms');
}

export async function createManagedRoom(body: {
  id: string;
  kind: string;
  video?: boolean | null;
  floor?: FloorOverrideEntry | null;
}): Promise<{ room: ManagedRoomEntry }> {
  return request('/managed-rooms', { method: 'POST', body: JSON.stringify(body) });
}

export async function updateManagedRoom(
  id: string,
  body: { kind?: string; video?: boolean | null; floor?: FloorOverrideEntry | null },
): Promise<{ room: ManagedRoomEntry }> {
  return request(`/managed-rooms/${encodeURIComponent(id)}`, {
    method: 'PUT',
    body: JSON.stringify(body),
  });
}

export async function deleteManagedRoom(id: string): Promise<void> {
  await request(`/managed-rooms/${encodeURIComponent(id)}`, { method: 'DELETE' });
}

// T9 evidence retention (K5/K14/7.3): declare (consent + audited), list,
// download (audited), withdraw (admin-only, irreversible). Raw audio body.
export interface EvidenceItemEntry {
  id: string;
  room_id: string;
  actor: string;
  label?: string;
  ts: number;
  retain_until: number;
  size: number;
}

export async function retainEvidence(
  blob: Blob,
  roomId: string,
  label = '',
): Promise<{ item: EvidenceItemEntry }> {
  const res = await apiFetch(
    `${BASE}/evidence?room_id=${encodeURIComponent(roomId)}&label=${encodeURIComponent(label)}`,
    {
      method: 'POST',
      headers: { 'Content-Type': 'audio/webm' },
      body: blob,
    },
  );
  if (res.status === 401) {
    const sess = getSession();
    if (!sess || sess.role === 'admin' || sess.role === 'dispatcher') redirectToLogin();
    throw await toApiError(res);
  }
  if (!res.ok) throw await toApiError(res);
  return res.json();
}

export async function listEvidence(): Promise<{
  items: EvidenceItemEntry[];
  count: number;
  retention_secs: number;
  source: string;
}> {
  return request('/evidence');
}

export async function fetchEvidenceBlob(id: string): Promise<Blob> {
  const res = await apiFetch(`${BASE}/evidence/${encodeURIComponent(id)}`);
  if (!res.ok) throw await toApiError(res);
  return res.blob();
}

export async function deleteEvidence(id: string): Promise<void> {
  await request(`/evidence/${encodeURIComponent(id)}`, { method: 'DELETE' });
}

export async function deleteRoom(roomId: string): Promise<void> {
  await request(`/rooms/${roomId}`, { method: 'DELETE' });
}

export async function getSfuRooms(): Promise<SfuRoomsResponse> {
  return request('/sfu/rooms');
}

export async function getSfuStats(producerId?: string, consumerId?: string): Promise<SfuStats> {
  const params = new URLSearchParams();
  if (producerId) params.set('producer_id', producerId);
  if (consumerId) params.set('consumer_id', consumerId);
  const qs = params.toString();
  return request(`/sfu/stats${qs ? `?${qs}` : ''}`);
}

// P4-2 (ADJ-1=B): floor snapshot is READ-ONLY here — the control face lives in
// the voice dispatch console (/dispatch/:room); a 404 means the room is not a
// designated talk room (floor disabled) and the caller should stop polling it.
/** One row of `GET /api/admin/floor` (V59 W1 aggregate). */
export interface FloorIndexRow {
  room_id: string;
  name: string | null;
  mode: string | null;
  state: string;
  roster_count?: number;
  queue?: unknown[];
  grants?: string[];
  grant_sources?: string[];
  generation?: number;
}

/** Read-only floor aggregate: every designated talk room, without joining. */
export async function getFloorIndex(): Promise<{ rooms: FloorIndexRow[]; floor_enabled?: boolean }> {
  return request('/floor');
}

/**
 * V59 P2: drop the sitting holder (admin-only REST). 409 when the floor is idle —
 * callers treat that as "already idle" and re-read the aggregate.
 */
export async function forceReleaseFloor(roomId: string): Promise<{
  room_id: string;
  mode: string | null;
  grants: string[];
  queue: unknown[];
  generation: number;
}> {
  return request(`/floor/${encodeURIComponent(roomId)}/force-release`, { method: 'POST' });
}

export async function getFloorSnapshot(roomId: string): Promise<FloorSnapshot> {
  return request(`/floor/${encodeURIComponent(roomId)}`);
}

export async function getVehicleStatus(): Promise<VehicleStatusResponse> {
  return request('/status');
}

// ── Security audit (persistent source when configured, else in-memory ring) ──
export async function getAuditEvents(params?: {
  limit?: number;
  offset?: number;
  kind?: string;
}): Promise<AuditListResponse> {
  const q = new URLSearchParams();
  if (params?.limit != null) q.set('limit', String(params.limit));
  if (params?.offset != null) q.set('offset', String(params.offset));
  if (params?.kind) q.set('kind', params.kind);
  const qs = q.toString();
  return request(`/audit${qs ? `?${qs}` : ''}`);
}

// ── Device management (AdminState) ──────────────────────────────────────
export async function getAdminDevices(): Promise<AdminDeviceListResponse> {
  return request('/devices');
}

export async function patchDevice(
  deviceId: string,
  patch: { name?: string | null; note?: string | null; labels?: Record<string, string> },
): Promise<{ updated: string }> {
  return request(`/devices/${encodeURIComponent(deviceId)}`, {
    method: 'PATCH',
    body: JSON.stringify(patch),
  });
}

export async function revokeDevice(deviceId: string): Promise<AdminDeviceRevoked> {
  return request(`/devices/${encodeURIComponent(deviceId)}`, { method: 'DELETE' });
}

export async function restoreDevice(deviceId: string): Promise<{ restored: string }> {
  return request(`/devices/${encodeURIComponent(deviceId)}/restore`, { method: 'POST' });
}

export interface ResetDeviceKeyResponse {
  device_id: string;
  status: string;
  enroll_token: string | null;
  prefix: string | null;
  expires_at: number | null;
  note: string;
}

export async function resetDeviceKey(deviceId: string): Promise<ResetDeviceKeyResponse> {
  return request(`/devices/${encodeURIComponent(deviceId)}/reset-key`, { method: 'POST' });
}

// ── Pending approval queue (device-enroll manual mode) ─────────────────
export async function getPendingDevices(): Promise<PendingDeviceListResponse> {
  return request('/devices/pending');
}

export async function approvePendingDevice(deviceId: string, name?: string): Promise<PendingDeviceApproved> {
  const body: { name?: string } = {};
  if (name && name.trim()) body.name = name.trim();
  return request(`/devices/${encodeURIComponent(deviceId)}/approve`, { method: 'POST', body: JSON.stringify(body) });
}

// ── Enrollment tokens (E1 / F8/F17) ────────────────────────────────────
export type EnrollmentTokenStatus = 'unused' | 'used' | 'revoked' | 'expired';

export interface EnrollmentTokenView {
  prefix: string;
  created_at: number;
  expires_at: number;
  bound_device_id: string | null;
  status: EnrollmentTokenStatus;
  used_at: number | null;
  used_by_device_id: string | null;
  label: string | null;
}

export interface IssuedEnrollmentToken {
  prefix: string;
  token: string;
  expires_at: number;
  bound_device_id: string | null;
}

export interface IssueEnrollmentResponse {
  tokens: IssuedEnrollmentToken[];
  csv: string;
  count: number;
  note: string;
}

export async function listEnrollmentTokens(): Promise<{ tokens: EnrollmentTokenView[]; count: number }> {
  return request('/enrollment-tokens');
}

export async function issueEnrollmentTokens(body: {
  count?: number;
  ttl_secs?: number;
  bound_device_id?: string;
  label?: string;
}): Promise<IssueEnrollmentResponse> {
  return request('/enrollment-tokens', { method: 'POST', body: JSON.stringify(body) });
}

export async function revokeEnrollmentToken(prefix: string): Promise<{ revoked: string }> {
  return request(`/enrollment-tokens/${encodeURIComponent(prefix)}`, { method: 'DELETE' });
}

// ── Account management (AdminState) ─────────────────────────────────────
export async function getAdminAccounts(): Promise<AdminAccountListResponse> {
  return request('/accounts');
}

export async function createAccount(username: string, password: string, role: string, vehicles: string[]): Promise<AdminAccountCreated> {
  return request('/accounts', { method: 'POST', body: JSON.stringify({ username, password, role, vehicles }) });
}

export async function updateAccount(username: string, patch: { role?: string; vehicles?: string[]; new_password?: string }): Promise<AdminAccountUpdated> {
  return request(`/accounts/${encodeURIComponent(username)}`, { method: 'PUT', body: JSON.stringify(patch) });
}

export async function deleteAccount(username: string): Promise<AdminAccountDeleted> {
  return request(`/accounts/${encodeURIComponent(username)}`, { method: 'DELETE' });
}

export interface AccountSessionView {
  jti: string;
  created_at: number;
  expires_at: number;
  oidc: boolean;
  peers: number;
}

export async function getAccountSessions(username: string): Promise<{ sessions: AccountSessionView[]; count: number }> {
  return request(`/accounts/${encodeURIComponent(username)}/sessions`);
}

export async function revokeAccountSession(username: string, jti: string): Promise<{ revoked: string }> {
  return request(`/accounts/${encodeURIComponent(username)}/sessions/${encodeURIComponent(jti)}`, { method: 'DELETE' });
}

export async function revokeAllAccountSessions(username: string): Promise<{ revoked: number }> {
  return request(`/accounts/${encodeURIComponent(username)}/sessions`, { method: 'DELETE' });
}

// ── API Keys management (accountless-client-auth T1; wire types stay admin-only here) ──
export interface AdminApiKey {
  key_id: string;
  role: string;
  vehicles: string[];
  label: string | null;
}

export interface AdminApiKeyListResponse { api_keys: AdminApiKey[] }
export interface AdminApiKeyCreated { key_id: string; secret: string; note: string }
export interface AdminApiKeyRevoked { revoked: string }

export async function getApiKeys(): Promise<AdminApiKeyListResponse> {
  return request('/apikeys');
}

export async function createApiKey(keyId: string, role: string, vehicles: string[], label: string | null): Promise<AdminApiKeyCreated> {
  return request('/apikeys', { method: 'POST', body: JSON.stringify({ key_id: keyId, role, vehicles, label }) });
}

export async function revokeApiKey(keyId: string): Promise<AdminApiKeyRevoked> {
  return request(`/apikeys/${encodeURIComponent(keyId)}`, { method: 'DELETE' });
}

// ── Read-only settings summary (no secrets) ──────────────────────────────
export interface AdminConfigSummary {
  listen_host: string;
  listen_port: number;
  rate_limit: number;
  room_capacity: number;
  consumer_limit_per_stream: number;
  session_ttl_secs?: number;
  oidc_session_ttl_secs?: number;
  auth_mode?: string;
  provider_id?: string | null;
  tls_enabled?: boolean;
  allow_insecure_http?: boolean;
}

export async function getConfigSummary(): Promise<AdminConfigSummary> {
  return request('/config');
}

export interface HealthResponse {
  overall: unknown;
  components: unknown[];
  uptime_seconds: number;
  version?: string;
}

export async function getHealth(): Promise<HealthResponse> {
  const res = await fetch('/health', { credentials: 'same-origin' });
  if (!res.ok) throw new ApiError(`Health check failed (${res.status})`, res.status);
  return res.json() as Promise<HealthResponse>;
}

/** Admin events WebSocket; browser cookie auth (no token in URL). */
export function connectEvents(): WebSocket {
  const protocol = window.location.protocol === 'https:' ? 'wss:' : 'ws:';
  return new WebSocket(`${protocol}//${window.location.host}/api/admin/events`);
}

// ── Server diagnostics / Bundles (Phase S S8) ──
export interface DiagItem {
  id: string;
  name: string;
  kind: string;
  size_bytes: number;
  time_start_ms: number;
  time_end_ms: number;
  status: string;
  download_url: string;
  can_download: boolean;
}

export interface DiagStatus {
  writing: {
    active: boolean;
    id?: string;
    name?: string;
    size_bytes?: number;
    started_at_ms?: number;
  };
  last_sealed_at_ms: number | null;
  healthy: boolean;
}

export async function listDiagnostics(): Promise<{ items: DiagItem[] }> {
  return request('/diagnostics');
}

export async function getDiagnosticsStatus(): Promise<DiagStatus> {
  return request('/diagnostics/status');
}
