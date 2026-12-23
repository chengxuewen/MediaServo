import { describe, expect, it } from 'vitest';
import { accessStateCopy, deriveAccessState } from './accessState';
import type { AuthCapabilities } from './auth';
import { ROLE_CAPABILITIES, roleCapabilityLines } from './roles';
import { authErrorMessage, validateReturnTo } from './auth';

const cap = (p: Partial<AuthCapabilities>): AuthCapabilities => ({
  schema_version: 1,
  provider_id: null,
  auth_mode: 'local',
  health: 'reachable',
  checked_at: 1,
  source: 'live',
  ...p,
});

describe('deriveAccessState (§7.1 F18 truth table)', () => {
  it('local + no provider = active', () => {
    expect(deriveAccessState(cap({}))).toBe('active');
    expect(accessStateCopy('active').tone).toBe('ok');
  });
  it('oidc + provider + reachable/live = delegated', () => {
    expect(deriveAccessState(cap({ auth_mode: 'oidc', provider_id: 'keycloak-dev' }))).toBe('delegated');
  });
  it('oidc degraded/stale = degraded', () => {
    expect(deriveAccessState(cap({ auth_mode: 'oidc', provider_id: 'kc', health: 'degraded', source: 'stale' }))).toBe('degraded');
    expect(deriveAccessState(cap({ auth_mode: 'oidc', provider_id: 'kc', health: 'unreachable', source: 'unknown' }))).toBe('degraded');
    expect(accessStateCopy('degraded').tone).toBe('warn');
  });
  it('oidc without provider or unknown mode = absent-gated', () => {
    expect(deriveAccessState(cap({ auth_mode: 'oidc', provider_id: null }))).toBe('absent-gated');
    expect(deriveAccessState(cap({ auth_mode: 'weird', provider_id: 'kc' }))).toBe('absent-gated');
    expect(accessStateCopy('absent-gated').tone).toBe('muted');
  });
});

describe('validateReturnTo whitelist', () => {
  it('accepts in-app routes and rejects off-site/injected values', () => {
    expect(validateReturnTo('/devices')).toBe('/devices');
    expect(validateReturnTo('/access?tab=keys')).toBe('/access?tab=keys');
    expect(validateReturnTo('https://evil.example/devices')).toBe('/');
    expect(validateReturnTo('//evil.example')).toBe('/');
    expect(validateReturnTo('/\\evil')).toBe('/');
    expect(validateReturnTo('/login')).toBe('/');
    expect(validateReturnTo('/api/auth/logout')).toBe('/');
    expect(validateReturnTo('/unknown-page')).toBe('/');
    expect(validateReturnTo(null)).toBe('/');
  });
});

describe('role capability single source', () => {
  it('fixed 4 roles; dispatcher never has write/control', () => {
    expect(ROLE_CAPABILITIES.map((r) => r.role)).toEqual(['viewer', 'operator', 'dispatcher', 'admin']);
    const dispatcher = ROLE_CAPABILITIES.find((r) => r.role === 'dispatcher')!;
    expect(dispatcher.control).toBe(false);
    expect(dispatcher.emergency).toBe(false);
    expect(dispatcher.configPush).toBe(false);
    expect(dispatcher.adminApi).toBe('read-only');
    expect(roleCapabilityLines(dispatcher).join('\n')).toContain('write APIs denied');
  });
  it('auth error copy is generic and status-mapped', () => {
    expect(authErrorMessage(401)).toContain('Sign in failed');
    expect(authErrorMessage(429)).toContain('Too many attempts');
    expect(authErrorMessage(503)).toContain('unavailable');
  });
});
