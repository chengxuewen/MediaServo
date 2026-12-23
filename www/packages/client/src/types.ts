// ── server wire types (P0/D270-R1: extracted verbatim from apps/admin api/client.ts — zero logic surface) ──

// Types
export interface Consumer { peer_id: string; connected_since: string; }
export interface StreamSnapshot { stream_id: string; consumers: Consumer[]; online: boolean; }
export interface DeviceSnapshot { device_id: string; online_since: string; streams: StreamSnapshot[]; }
export interface DeviceListResponse { devices: DeviceSnapshot[]; total_devices: number; }
export interface StatsResponse { active_rooms: number; total_peers: number; active_connections: number; }

// H3: SFU room summary (data source for the audio conference panel).
export interface SfuRoom {
  room_id: string;
  participants: number;
  producers: number;
  consumers: number;
  audio: boolean;
  producer_ids: string[];
  consumer_ids: string[];
}
export interface SfuRoomsResponse { rooms: SfuRoom[]; }

// P4-2: floor snapshot + policy (admin REST GET /api/admin/floor/:room;
// mirrors floor_json on the server — read-only console surface, ADJ-1=B).
// FloorQueueEntry is the wire type from ./floor (single source, no re-def).
import type { FloorQueueEntry } from './floor';
export type { FloorQueueEntry };
export interface FloorLimitsInfo { max_peers: number; max_queue: number; max_hold_secs: number; media_grace_secs: number; }
export interface FloorSnapshot {
  room_id: string;
  mode: string;
  grants: string[];
  /** V60: parallel to `grants` (`mic` | `synthetic`). */
  grant_sources?: string[];
  muted: string[];
  queue: FloorQueueEntry[];
  generation: number;
  limits: FloorLimitsInfo;
}

// H3: SfuStats (mirrors the WS signaling SfuStats — the H2 protocol admin surface).
export interface SfuStats {
  producer_id?: string;
  consumer_id?: string;
  kind?: 'audio' | 'video' | 'data';
  byte_count: number;
  packet_count: number;
  score: number;
}

// P3 slice ③a (B5 corrected contract): GET /api/admin/sfu/stats WITHOUT params returns
// the full live producer/consumer list ({ streams: [...] }) — distinct from the
// single-stream SfuStats shape above (?producer_id / ?consumer_id). Wire mirror of
// server sfu.rs stream_stat_row + transport observation fields. "In the table = alive":
// a row is present only when its transport has a selected ICE tuple; unmeasured
// transport fields stay present as null (never absent). No paused/label field exists
// on this surface — liveness = presence; stream-label addressing comes from the device
// registry (/rooms streams) for registered devices.
export interface SfuStreamStatRow {
  room: string;
  /** registered device id; null = ownerless room. */
  owner: string | null;
  peer_id: string;
  role: 'producer' | 'consumer';
  /** producer/consumer uuid — single-stream metrics address (?producer_id=<id>). */
  id: string;
  kind: 'audio' | 'video' | 'data';
  byte_count: number;
  packet_count: number;
  /** 0-10 transport score. */
  score: number;
  transport_id: string;
  local_port: number | null;
  remote_ip: string | null;
  remote_port: number | null;
  /** fractionLost 0-1 ratio (never integer-truncated). */
  rtp_packet_loss_sent: number | null;
  rtp_packet_loss_received: number | null;
  available_outgoing_bitrate: number | null;
  available_incoming_bitrate: number | null;
  /** V44: business label the Host sent with Produce (producer rows only; the stream /
   *  camera id). Absent when the producer was created without one. */
  label?: string;
}
export interface SfuStatsListResponse { streams: SfuStreamStatRow[]; }

// SB-5 audit ring (B6 face): GET /api/admin/audit — kind-tagged events (snake_case)
// + unix-second ts. Core-in-memory ring (cap 256, NOT persisted across restarts).
// Wire mirror of server audit.rs AuditEvent (serde tag="kind"); per-variant fields
// vary (peer_id/device_id/room_id/stream_id/actor/username/action/…), hence the index signature.
export interface AuditEventEntry { kind: string; ts: number; [field: string]: unknown; }
export interface AuditListResponse {
  events: AuditEventEntry[];
  count: number;
  total?: number;
  limit?: number;
  offset?: number;
  source: string;
  retention: string;
  verification?: unknown;
}

// H3: multi-vehicle status report (StatusReport wire mirror — E3).
export interface TopicFlow {
  topic: string;
  fps: number;
  bps: number;
  last_ts_mono_ns: number;
  frames: number;
  stalled: boolean;
  /** camera-chain S6 CC41: latest state/reason/message from telemetry/video/<id> (additive). */
  state?: string | null;
  reason?: string | null;
  message?: string | null;
}
export interface CameraStatusEntry {
  id: string;
  state: string;
  reason?: string | null;
  message?: string | null;
}
export interface StreamFlow { id: string; bytes_sent: number; frames_encoded: number; frame_width: number; frame_height: number; connected: boolean; }
export interface ProcessState { name: string; running: boolean; expected: boolean; }
export interface ChildSignal { src: string; connected: boolean; last_msg_secs: number; }
export interface SignalStatus {
  remote_connected: boolean;
  remote_since_secs?: number;
  remote_peer_id: string;
  children: ChildSignal[];
  agent_uptime_secs: number;
}
export interface StatusReport {
  room_id: string;
  topics: TopicFlow[];
  streams: StreamFlow[];
  processes: ProcessState[];
  signal: SignalStatus;
  ts: number;
  config_version: number;
  /** camera-chain S6 CC41 (additive): last apply failure (redacted, <=256B). */
  last_apply_error?: string | null;
  /** camera-chain S6 CC41/CC14 (additive): one-shot removed-source events. */
  stopped?: CameraStatusEntry[];
}
export interface VehicleStatusResponse { vehicles: { room_id: string; report: StatusReport }[]; }
// Device/account admin (AdminState — authorized device and account management endpoints)
export interface DeviceInventory {
  serial?: string | null;
  model?: string | null;
  os?: string | null;
  macs?: string[];
}
export interface AdminDevice {
  device_id: string;
  public_key: string | null;
  status: 'approved' | 'awaiting' | 'revoked' | string;
  name: string | null;
  note: string | null;
  labels: Record<string, string>;
  name_source: string | null;
  note_source: string | null;
  inventory: DeviceInventory | null;
  first_seen_ms: number | null;
  last_ip: string | null;
}
export interface AdminDeviceListResponse { devices: AdminDevice[]; count: number; }
export interface AdminDeviceRevoked { device_id?: string; revoked?: string | boolean; }
// device-enroll §5.4: pending approval queue (signature verified, not yet enrolled; in-memory table cleared on restart)
export interface PendingDevice {
  device_id: string;
  public_key: string;
  public_key_short?: string;
  first_seen_ms: number;
  verified: boolean;
  name?: string | null;
  note?: string | null;
  inventory?: DeviceInventory | null;
  first_seen_ip?: string | null;
}
export interface PendingDeviceListResponse { pending: PendingDevice[]; count: number; }
export interface PendingDeviceApproved { device_id: string; public_key?: string; name?: string | null; note?: string; }
export type AccountRole = 'viewer' | 'operator' | 'admin' | 'dispatcher';
export interface AdminAccount { username: string; role: string; vehicles: string[]; }
export interface AdminAccountListResponse { accounts: AdminAccount[]; count: number; }
export interface AdminAccountCreated { created: string; }
export interface AdminAccountUpdated { updated: string; }
export interface AdminAccountDeleted { deleted: string; }
