// Single UI source for the fixed 4-role capability matrix (PLAN §7.2 / UI-2).
// Mirrors mediaservo-server roles.rs can_* (do not invent extra permissions).

import type { AccountRole } from './types';
export type { AccountRole };

export interface RoleCapability {
  role: AccountRole;
  summary: string;
  pull: 'allowlisted' | 'all';
  control: boolean;
  emergency: boolean;
  configPush: boolean;
  status: boolean;
  diagnosticsList: boolean;
  diagnosticsDownload: boolean;
  adminApi: 'none' | 'read-only' | 'full';
  deviceScope: 'allowlisted' | 'all' | 'none';
}

export const ROLE_CAPABILITIES: readonly RoleCapability[] = [
  {
    role: 'viewer',
    summary: 'Watch allowlisted vehicles and join audio rooms. No control, status or admin access.',
    pull: 'allowlisted',
    control: false,
    emergency: false,
    configPush: false,
    status: false,
    diagnosticsList: false,
    diagnosticsDownload: false,
    adminApi: 'none',
    deviceScope: 'allowlisted',
  },
  {
    role: 'operator',
    summary: 'Watch allowlisted vehicles, control them and trigger emergency stop (audited). No config or admin.',
    pull: 'allowlisted',
    control: true,
    emergency: true,
    configPush: false,
    status: true,
    diagnosticsList: false,
    diagnosticsDownload: false,
    adminApi: 'none',
    deviceScope: 'allowlisted',
  },
  {
    role: 'dispatcher',
    summary: 'Read-only operations: monitor wall, intercom/dispatch and diagnostics list. No writes, control or config.',
    pull: 'all',
    control: false,
    emergency: false,
    configPush: false,
    status: true,
    diagnosticsList: true,
    diagnosticsDownload: false,
    adminApi: 'read-only',
    deviceScope: 'all',
  },
  {
    role: 'admin',
    summary: 'Full operations plus Accounts, Access, Devices, Audit and Settings management.',
    pull: 'all',
    control: true,
    emergency: true,
    configPush: true,
    status: true,
    diagnosticsList: true,
    diagnosticsDownload: true,
    adminApi: 'full',
    deviceScope: 'all',
  },
] as const;

export function roleCapability(role: string): RoleCapability | null {
  return ROLE_CAPABILITIES.find((r) => r.role === role) ?? null;
}

/** Human-readable effective permission summary shown in the account editor. */
export function roleCapabilityLines(cap: RoleCapability): string[] {
  const scope = cap.deviceScope === 'all'
    ? 'all devices'
    : cap.deviceScope === 'allowlisted'
      ? 'selected devices only (empty = no device access)'
      : 'no devices';
  return [
    `Device scope: ${scope}`,
    `Pull streams: ${cap.pull === 'all' ? 'all devices' : 'selected devices'}`,
    cap.control ? 'Control: allowed' : 'Control: not allowed',
    cap.emergency ? 'Emergency stop: allowed (audited)' : 'Emergency stop: not allowed',
    cap.configPush ? 'Config push: allowed' : 'Config push: not allowed',
    cap.status ? 'Status/alarms: allowed' : 'Status/alarms: not allowed',
    cap.adminApi === 'full'
      ? 'Admin pages: full read/write'
      : cap.adminApi === 'read-only'
        ? 'Admin pages: view-only operational pages; write APIs denied'
        : 'Admin pages: none (profile/settings only)',
  ];
}
