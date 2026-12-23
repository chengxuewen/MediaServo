// PLAN §7.1 F18: /api/auth/capabilities -> 4-state UI truth table (single source).
import type { AuthCapabilities } from './auth';

export type AccessUiState = 'active' | 'delegated' | 'degraded' | 'absent-gated';

export function deriveAccessState(cap: AuthCapabilities): AccessUiState {
  if (cap.auth_mode === 'local' && !cap.provider_id) return 'active';
  if (cap.auth_mode === 'oidc' && cap.provider_id) {
    if (cap.health === 'reachable' && cap.source === 'live') return 'delegated';
    return 'degraded';
  }
  return 'absent-gated';
}

export function accessStateCopy(state: AccessUiState): { title: string; detail: string; tone: 'ok' | 'info' | 'warn' | 'muted' } {
  switch (state) {
    case 'active':
      return {
        title: 'Active — local accounts',
        detail: 'Authentication is handled by local cockpit accounts. No external identity provider is configured.',
        tone: 'ok',
      };
    case 'delegated':
      return {
        title: 'Delegated — unified sign-in',
        detail: 'Sign-in is delegated to the configured identity provider and reported healthy.',
        tone: 'info',
      };
    case 'degraded':
      return {
        title: 'Degraded — provider unavailable',
        detail: 'The identity provider is unreachable or stale. Existing local sessions stay valid; break-glass is the emergency path.',
        tone: 'warn',
      };
    default:
      return {
        title: 'Absent / gated — provider not enabled',
        detail: 'No identity provider is configured. AccessBase integration is not enabled in this build.',
        tone: 'muted',
      };
  }
}
