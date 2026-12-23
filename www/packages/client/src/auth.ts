// ── Browser session auth (M6 / F2/F3/F14/F16) ────────────────────────────────
// Browser sessions live in the HttpOnly cookie set by /api/auth/login, OIDC callback
// and break-glass; the CSRF token is held in memory only. Nothing is stored in
// localStorage/sessionStorage and no token is placed in URLs. SDK/CLI callers use
// explicit Bearer tokens from /api/auth/exchange (never touched by this module).

const LOGIN_URL = '/api/auth/login';
const SESSION_URL = '/api/auth/session';
const LOGOUT_URL = '/api/auth/logout';
const WS_TICKET_URL = '/api/auth/ws-ticket';
const BREAK_GLASS_URL = '/api/auth/break-glass';
const CAPABILITIES_URL = '/api/auth/capabilities';

export type AuthMode = 'local' | 'oidc';

export interface AuthSession {
  username: string;
  role: string;
  vehicles?: string[];
  auth_mode?: string;
  expires_at?: number;
}

export interface LoginResponse {
  username: string;
  role: string;
  expires_in_secs: number;
  csrf_token?: string;
  break_glass?: boolean;
}

export interface AuthCapabilities {
  schema_version: number;
  provider_id: string | null;
  auth_mode: string;
  health: string;
  checked_at: number;
  source: string;
}

export class AuthRequestError extends Error {
  status: number;
  retryAfter?: number;
  constructor(message: string, status: number, retryAfter?: number) {
    super(message);
    this.name = 'AuthRequestError';
    this.status = status;
    this.retryAfter = retryAfter;
  }
}

let currentSession: AuthSession | null = null;
let csrfToken: string | null = null;
const authListeners = new Set<() => void>();

function notifyAuth() {
  authListeners.forEach((fn) => fn());
}

export function subscribeAuth(fn: () => void): () => void {
  authListeners.add(fn);
  return () => {
    authListeners.delete(fn);
  };
}

export function getSession(): AuthSession | null {
  return currentSession;
}

export function hasSession(): boolean {
  return currentSession !== null;
}

export function getRole(): string | null {
  return currentSession?.role ?? null;
}

export function getUsername(): string | null {
  return currentSession?.username ?? null;
}

export function getAuthMode(): string | null {
  return currentSession?.auth_mode ?? null;
}

/** CSRF token is memory-only and injected as X-CSRF-Token on browser mutations. */
export function getCsrfToken(): string | null {
  return csrfToken;
}

function setSession(session: AuthSession, csrf?: string | null) {
  currentSession = session;
  if (csrf !== undefined) csrfToken = csrf;
  notifyAuth();
}

export function clearSession() {
  currentSession = null;
  csrfToken = null;
  notifyAuth();
}

function retryAfterOf(res: Response): number | undefined {
  const raw = res.headers.get('retry-after');
  if (!raw) return undefined;
  const n = Number(raw);
  return Number.isFinite(n) ? n : undefined;
}

export function authErrorMessage(status: number): string {
  if (status === 401) return 'Sign in failed — check your username and password.';
  if (status === 403) return 'This account is not permitted to sign in.';
  if (status === 423) return 'Account is locked — contact an administrator.';
  if (status === 429) return 'Too many attempts — wait a moment and try again.';
  if (status === 503) return 'Authentication service is unavailable — try again later.';
  return 'Sign in failed — try again.';
}

async function authResponseError(res: Response): Promise<AuthRequestError> {
  return new AuthRequestError(authErrorMessage(res.status), res.status, retryAfterOf(res));
}

/** Only same-origin in-app routes are valid post-login targets (returnTo whitelist). */
export function validateReturnTo(raw: string | null | undefined): string {
  if (!raw) return '/';
  if (!raw.startsWith('/') || raw.startsWith('//') || raw.includes('\\')) return '/';
  if (/[\u0000-\u001f]/.test(raw)) return '/';
  const path = raw.split(/[?#]/)[0];
  const allowed = ['/', '/settings', '/admin', '/access', '/audit', '/devices', '/accounts', '/apikeys',
    '/monitor', '/intercom', '/rooms', '/vehicles', '/evidence', '/bundles'];
  if (!allowed.some((p) => path === p || path.startsWith(`${p}/`))) return '/';
  if (path === '/login' || path.startsWith('/login/')) return '/';
  return raw;
}

function applyLoginBody(data: LoginResponse, authMode?: string): LoginResponse {
  const expiresAt = data.expires_in_secs ? Math.floor(Date.now() / 1000) + data.expires_in_secs : undefined;
  setSession(
    {
      username: data.username,
      role: data.role,
      auth_mode: authMode,
      expires_at: expiresAt,
    },
    data.csrf_token ?? null,
  );
  return data;
}

/** Browser login: server sets the HttpOnly session cookie; body carries no token. */
export async function login(username: string, password: string, baseUrl = ''): Promise<LoginResponse> {
  const res = await fetch(`${baseUrl}${LOGIN_URL}`, {
    method: 'POST',
    credentials: 'same-origin',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ username, password }),
  });
  if (!res.ok) throw await authResponseError(res);
  const data = (await res.json()) as LoginResponse;
  return applyLoginBody(data, 'local');
}

export async function loginBreakGlass(
  username: string,
  reason: string,
  secret: string,
  baseUrl = '',
): Promise<LoginResponse> {
  const res = await fetch(`${baseUrl}${BREAK_GLASS_URL}`, {
    method: 'POST',
    credentials: 'same-origin',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ username, reason, carrier: 'credential', secret }),
  });
  if (!res.ok) throw await authResponseError(res);
  const data = (await res.json()) as LoginResponse;
  return applyLoginBody(data, 'local');
}

export function oidcLoginUrl(returnTo?: string | null): string {
  return `/api/auth/oidc/login?return_to=${encodeURIComponent(validateReturnTo(returnTo))}`;
}

/** Fetch /api/auth/session to restore login state after a reload (cookie-only). */
export async function refreshSession(baseUrl = ''): Promise<AuthSession | null> {
  try {
    const res = await fetch(`${baseUrl}${SESSION_URL}`, {
      credentials: 'same-origin',
      headers: { Accept: 'application/json' },
    });
    if (res.status === 401 || res.status === 403) {
      clearSession();
      return null;
    }
    if (!res.ok) {
      throw new AuthRequestError(`Session check failed (${res.status})`, res.status, retryAfterOf(res));
    }
    const data = (await res.json()) as {
      username: string;
      role: string;
      vehicles?: string[];
      auth_mode?: string;
      expires_at?: number;
      csrf_token?: string | null;
    };
    setSession(
      {
        username: data.username,
        role: data.role,
        vehicles: data.vehicles,
        auth_mode: data.auth_mode,
        expires_at: data.expires_at,
      },
      data.csrf_token ?? null,
    );
    return currentSession;
  } catch (e) {
    if (e instanceof AuthRequestError) throw e;
    return null;
  }
}

export async function fetchCapabilities(baseUrl = ''): Promise<AuthCapabilities> {
  const res = await fetch(`${baseUrl}${CAPABILITIES_URL}`, { credentials: 'same-origin' });
  if (!res.ok) throw await authResponseError(res);
  return (await res.json()) as AuthCapabilities;
}

/** 30s one-time WS ticket for callers that cannot rely on same-origin cookies. */
export async function fetchWsTicket(baseUrl = ''): Promise<{ ticket: string; expires_in_secs: number }> {
  const res = await apiFetch(`${baseUrl}${WS_TICKET_URL}`, { method: 'POST' });
  if (!res.ok) throw new AuthRequestError(`WS ticket failed (${res.status})`, res.status, retryAfterOf(res));
  return (await res.json()) as { ticket: string; expires_in_secs: number };
}

/**
 * Local-session logout: invalidate server-side first (disconnect peers), then clear
 * local state. OIDC sessions go through /api/auth/oidc/logout for RP-initiated logout.
 */
export async function logout(baseUrl = ''): Promise<'redirect' | 'local'> {
  const mode = currentSession?.auth_mode;
  if (mode === 'oidc') {
    clearSession();
    if (typeof window !== 'undefined') window.location.assign(`${baseUrl}/api/auth/oidc/logout`);
    return 'redirect';
  }
  const headers: Record<string, string> = { 'Content-Type': 'application/json' };
  if (csrfToken) headers['X-CSRF-Token'] = csrfToken;
  try {
    await fetch(`${baseUrl}${LOGOUT_URL}`, {
      method: 'POST',
      credentials: 'same-origin',
      headers,
      body: '{}',
    });
  } finally {
    clearSession();
  }
  return 'local';
}

/** Fetch wrapper for cookie-authenticated browser calls (CSRF header in memory). */
export async function apiFetch(input: RequestInfo | URL, init: RequestInit = {}): Promise<Response> {
  const method = (init.method ?? 'GET').toUpperCase();
  const headers = new Headers(init.headers ?? {});
  if (!['GET', 'HEAD', 'OPTIONS'].includes(method) && csrfToken && !headers.has('X-CSRF-Token')) {
    headers.set('X-CSRF-Token', csrfToken);
  }
  return fetch(input, { ...init, credentials: 'same-origin', headers });
}

// ── Pure JWT helpers (SDK/CLI bearer tokens stay supported; not used by browsers) ──

export interface JwtClaims {
  sub?: string;
  role?: string;
  vehicles?: string[];
  iat?: number;
  exp?: number;
}

/** base64url-decode the JWT payload (no library dependency; malformed structure → null). */
export function parseToken(token: string): JwtClaims | null {
  try {
    const payload = token.split('.')[1];
    if (!payload) return null;
    return JSON.parse(atob(payload.replace(/-/g, '+').replace(/_/g, '/')));
  } catch {
    return null;
  }
}

/** Whether the JWT exp (seconds) has passed; missing exp or a parse failure counts as expired. */
export function isTokenExpired(token: string): boolean {
  const claims = parseToken(token);
  return !claims?.exp || claims.exp * 1000 <= Date.now();
}
