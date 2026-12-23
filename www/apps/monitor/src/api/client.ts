// ── monitor REST surface (consumer of /api/admin; M6 cookie + CSRF auth) ──
// Auth helpers/wire types come from @mediaservo/client (single source); request()
// is monitor-local glue mirroring admin api/client.ts.
import { apiFetch, clearSession, getSession } from '@mediaservo/client';
import type { AuditListResponse, DeviceListResponse, SfuRoomsResponse, SfuStats, SfuStatsListResponse } from '@mediaservo/client';

export * from '@mediaservo/client';

const BASE = '/api/admin';

export class MonitorApiError extends Error {
  status: number;
  retryAfter?: number;
  constructor(message: string, status: number, retryAfter?: number) {
    super(message);
    this.name = 'MonitorApiError';
    this.status = status;
    this.retryAfter = retryAfter;
  }
}

async function request<T>(path: string, opts?: RequestInit): Promise<T> {
  const res = await apiFetch(`${BASE}${path}`, opts);
  if (res.status === 401) {
    const sess = getSession();
    if (!sess || sess.role === 'admin' || sess.role === 'dispatcher') {
      clearSession();
      window.location.hash = '#/login';
    }
    throw new MonitorApiError('Authentication required — please sign in', 401);
  }
  if (!res.ok) {
    let msg = `Request failed (${res.status})`;
    if (res.status === 429) msg = 'Too many requests — try again later';
    else if (res.status === 503) msg = 'Service unavailable — try again later';
    else if (res.status === 403) msg = 'You do not have permission to perform this action';
    else {
      const body = (await res.json().catch(() => null)) as { error?: string } | null;
      if (body?.error) msg = body.error;
    }
    const raw = res.headers.get('retry-after');
    const retry = raw && Number.isFinite(Number(raw)) ? Number(raw) : undefined;
    throw new MonitorApiError(msg, res.status, retry);
  }
  return res.json() as Promise<T>;
}

export async function getDevices(): Promise<DeviceListResponse> {
  return request('/rooms');
}

export async function getSfuRooms(): Promise<SfuRoomsResponse> {
  return request('/sfu/rooms');
}

export async function getSfuStatsList(): Promise<SfuStatsListResponse> {
  return request('/sfu/stats');
}

export async function getSfuStats(producerId?: string, consumerId?: string): Promise<SfuStats> {
  const params = new URLSearchParams();
  if (producerId) params.set('producer_id', producerId);
  if (consumerId) params.set('consumer_id', consumerId);
  const qs = params.toString();
  return request(`/sfu/stats${qs ? `?${qs}` : ''}`);
}

export async function getAuditEvents(): Promise<AuditListResponse> {
  return request('/audit');
}

/** Admin events WebSocket; browser cookie auth (no token in URL). */
export function connectEvents(): WebSocket {
  const protocol = window.location.protocol === 'https:' ? 'wss:' : 'ws:';
  return new WebSocket(`${protocol}//${window.location.host}/api/admin/events`);
}
