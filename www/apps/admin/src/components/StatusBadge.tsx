interface StatusBadgeProps {
  status: 'online' | 'offline' | 'degraded';
}

const colors: Record<string, string> = {
  online: 'var(--ms-color-success)',
  offline: 'var(--ms-color-danger)',
  degraded: 'var(--ms-color-warning)',
};

export default function StatusBadge({ status }: StatusBadgeProps) {
  return (
    <span className="status-badge" style={{ color: 'var(--ms-color-text-secondary)' }}>
      <span className="status-dot" style={{ background: colors[status] }} />
      {status}
    </span>
  );
}
