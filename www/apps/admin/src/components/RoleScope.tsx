// Shared role capability summary + searchable device multi-select (UI-2).
// Used by Accounts and API Keys so both consume the same single-source matrix.
import { useState } from 'react';
import { Field, Input } from '@mediaservo/react';
import {
  roleCapability,
  roleCapabilityLines,
  type AccountRole,
  type AdminDevice,
} from '../api/client';

const chipStyle = {
  display: 'inline-block',
  padding: '0 var(--ms-space-2)',
  border: '1px solid var(--ms-color-border)',
  borderRadius: 'var(--ms-radius-full)',
  fontSize: 'var(--ms-font-size-xs)',
  color: 'var(--ms-color-text-secondary)',
} as const;

const monoStyle = { fontFamily: 'var(--ms-font-family-mono)' } as const;

export function RoleCapabilityPanel({ role }: { role: AccountRole }) {
  const cap = roleCapability(role);
  if (!cap) return null;
  return (
    <div aria-label="Effective permissions" style={{ border: '1px solid var(--ms-color-border)', borderRadius: 'var(--ms-radius-md)', padding: 'var(--ms-space-2) var(--ms-space-3)', background: 'var(--ms-color-surface-subtle)', marginBottom: 'var(--ms-space-2)' }}>
      <strong style={{ fontSize: 'var(--ms-font-size-sm)' }}>{role}</strong>
      <p style={{ fontSize: 'var(--ms-font-size-xs)', color: 'var(--ms-color-text-secondary)', margin: '2px 0' }}>{cap.summary}</p>
      <ul style={{ margin: 0, paddingLeft: 18, fontSize: 'var(--ms-font-size-xs)', color: 'var(--ms-color-text-tertiary)' }}>
        {roleCapabilityLines(cap).map((line) => <li key={line}>{line}</li>)}
      </ul>
    </div>
  );
}

export function DeviceScopePicker({
  role,
  selected,
  knownDevices,
  onChange,
  disabled,
  idPrefix,
}: {
  role: AccountRole;
  selected: string[];
  knownDevices: AdminDevice[];
  onChange: (next: string[]) => void;
  disabled?: boolean;
  idPrefix: string;
}) {
  const [search, setSearch] = useState('');
  const fixedAll = role === 'admin' || role === 'dispatcher';
  const q = search.trim().toLowerCase();
  const options = knownDevices.filter((d) => {
    const hay = `${d.device_id} ${d.name ?? ''}`.toLowerCase();
    return !q || hay.includes(q);
  });
  const selectedSet = new Set(selected);

  const toggle = (id: string) => {
    if (fixedAll || disabled) return;
    onChange(selectedSet.has(id) ? selected.filter((v) => v !== id) : [...selected, id]);
  };

  const addManual = () => {
    const v = search.trim();
    if (!v || fixedAll || disabled) return;
    if (!selected.includes(v)) onChange([...selected, v]);
    setSearch('');
  };

  if (fixedAll) {
    return (
      <div>
        <Field label="Device scope" htmlFor={`${idPrefix}-scope-fixed`}>
          <Input id={`${idPrefix}-scope-fixed`} value="All devices (role ignores explicit device scope)" readOnly aria-label="Device scope" />
        </Field>
        <p role="note" style={{ fontSize: 'var(--ms-font-size-xs)', color: 'var(--ms-color-text-tertiary)', margin: '4px 0 0' }}>
          admin and dispatcher can access all devices; the device allowlist is ignored for these roles.
        </p>
        {selected.length > 0 && (
          <p style={{ fontSize: 'var(--ms-font-size-xs)', color: 'var(--ms-color-text-tertiary)', margin: '2px 0 0' }}>
            Stored allowlist: {selected.join(', ')} (kept for audit, not enforced for this role)
          </p>
        )}
      </div>
    );
  }

  return (
    <div>
      <Field label="Device scope (searchable multi-select)" htmlFor={`${idPrefix}-scope-search`}>
        <Input
          id={`${idPrefix}-scope-search`}
          placeholder="Search devices to add…"
          value={search}
          onChange={(e) => setSearch(e.target.value)}
          onKeyDown={(e) => { if (e.key === 'Enter') { e.preventDefault(); addManual(); } }}
          disabled={disabled}
        />
      </Field>
      <p role="note" style={{ fontSize: 'var(--ms-font-size-xs)', color: 'var(--ms-color-text-tertiary)', margin: '4px 0' }}>
        Empty = no device access. Select only the devices this {role} may access. Devices are vehicle/device IDs.
      </p>
      <div style={{ display: 'flex', gap: 'var(--ms-space-1)', flexWrap: 'wrap', marginBottom: 'var(--ms-space-2)' }} aria-label="Selected devices">
        {selected.length === 0 && <span style={chipStyle}>no devices</span>}
        {selected.map((v) => (
          <button
            key={v}
            type="button"
            style={{ ...chipStyle, background: 'none', cursor: disabled ? 'not-allowed' : 'pointer' }}
            aria-label={`Remove ${v}`}
            disabled={disabled}
            onClick={() => onChange(selected.filter((x) => x !== v))}
          >
            {v} ×
          </button>
        ))}
      </div>
      <div role="group" aria-label="Available devices" style={{ maxHeight: 150, overflowY: 'auto', border: '1px solid var(--ms-color-border)', borderRadius: 'var(--ms-radius-sm)', padding: 'var(--ms-space-1)' }}>
        {options.length === 0 && (
          <p style={{ fontSize: 'var(--ms-font-size-xs)', color: 'var(--ms-color-text-tertiary)', margin: 0, padding: 4 }}>
            {q ? 'No matching device — press Enter to add as a device ID.' : 'No registered devices yet — type a device ID and press Enter.'}
          </p>
        )}
        {options.map((d) => (
          <label key={d.device_id} style={{ display: 'flex', alignItems: 'center', gap: 'var(--ms-space-2)', fontSize: 'var(--ms-font-size-sm)', padding: '2px 4px' }}>
            <input
              type="checkbox"
              checked={selectedSet.has(d.device_id)}
              onChange={() => toggle(d.device_id)}
              disabled={disabled}
            />
            <span style={monoStyle}>{d.device_id}</span>
            {d.name && <span style={{ color: 'var(--ms-color-text-tertiary)', fontSize: 'var(--ms-font-size-xs)' }}>{d.name}</span>}
            <span style={{ marginLeft: 'auto', fontSize: 'var(--ms-font-size-xs)', color: 'var(--ms-color-text-tertiary)' }}>{d.status}</span>
          </label>
        ))}
      </div>
    </div>
  );
}
