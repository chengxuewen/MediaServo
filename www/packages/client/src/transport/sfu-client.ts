// SFU Consumer Client — mediasoup-client core (P1/D270-R2 core swap)
// Flow: get_router_rtp_capabilities → Device.load → create_web_rtc_transport(recv)
//       → device.createRecvTransport(opts) → 'connect'→connect_web_rtc_transport(dtls)
//       → new_producer → consume(rtp_capabilities=device.rtpCapabilities) → consumed
//       → transport.consume → track。
// The resilience layer (W1-W5/F2/H1/H3/V2) stays structurally isomorphic to the old implementation — hand-rolled SDP/ORTC logic (hand-built offers / hardcoded PT /
// videoRtpCapabilities, the PIT-173/PIT-55/PIT-56 debt cluster) is now handled by the official mediasoup-client implementation (C18).
// P2P fallback removed: the all-SFU decision (2026-08-25 — server rooms are uniformly DeviceStream, SDP/ICE relay dropped)
// means the old P2P path never worked anyway — sdp/ice broadcasts are silently ignored (noise); negotiation failures go through the round engine.

import { Device } from 'mediasoup-client';
import type { Consumer, Transport as MsTransport } from 'mediasoup-client/types';
import type { DtlsParameters as MsDtlsParameters, RtpParameters } from 'mediasoup-client/types';
import { avgDecodeMs as computeAvgDecodeMs, playoutMs as computePlayoutMs, rttMs } from '../stats-math';
import { findAnchor, latencySamples, summarize } from '../trailer-latency';
import { probeBudget } from '../probe-budget';
import { SIGNALING_PROTOCOL_VERSION } from '../protocol';

// RFC 8285 extmap that carries the absolute capture time; Chrome gates it to
// "stopped" by default, so the receiver must opt in to negotiate it.
const ABS_CAPTURE_TIME_URI = 'http://www.webrtc.org/experiments/rtp-hdrext/abs-capture-time';

// ── server wire (snake_case SignalingMessage) ↔ mediasoup-client (camel) mapping pure functions ──
// Single convergence point (design §3): vitest replays the P1.1 message wire shapes directly.

interface WireIceParams { username_fragment: string; password: string }
interface WireDtlsParams { fingerprints: { algorithm: string; value: string }[]; role: string }
// The server IceCandidate struct uses rename_all=camelCase (candidateType); handwritten candidate_type kept for compatibility.
interface WireIceCandidate {
  ip: string; port: number; protocol: string; foundation: string; priority: number;
  candidateType?: string; candidate_type?: string;
}
interface TransportCreated {
  transport_id: string;
  ice_parameters: WireIceParams;
  dtls_parameters: WireDtlsParams;
  ice_candidates?: WireIceCandidate[];
}

export function mapIceParameters(p: WireIceParams): { usernameFragment: string; password: string; iceLite: true } {
  // iceLite always true = a design invariant of mediasoup server transports (worker-side ICE-Lite); the server wire's
  // IceParameters does not carry the flag; the handler emits a=ice-lite in the remote SDP based on iceParameters.iceLite —
  // if missing, the browser treats the peer as full-ICE and STUN checks get misdirected/mistimed (located via A/B packet capture: req 95/resp 0).
  return { usernameFragment: p.username_fragment, password: p.password, iceLite: true };
}

export function mapDtlsParameters(p: WireDtlsParams): MsDtlsParameters {
  return {
    role: p.role as MsDtlsParameters['role'],
    fingerprints: p.fingerprints.map((f) => ({ algorithm: f.algorithm, value: f.value })),
  } as MsDtlsParameters;
}

export function mapIceCandidates(list: WireIceCandidate[]): Array<Record<string, unknown>> {
  return list.map((c) => ({
    foundation: c.foundation,
    priority: c.priority,
    ip: c.ip,
    port: c.port,
    protocol: c.protocol,
    type: c.candidateType ?? c.candidate_type ?? 'host',
  }));
}

/** O21 consumer metadata: which producer/label a delivered stream belongs to
 *  (M1 mode delivers one callback per producer — the UI keys tracks by this). */
export interface StreamMeta {
  producerId: string;
  label?: string;
  /**
   * Wire `peer_id` of the producer's owner, straight from the `new_producer`
   * frame. The channel view keys per-participant listen volume by this value,
   * so it must survive the consume path (it used to be dropped).
   */
  peerId?: string;
}
/** O21 pure label-filter predicate (unit-tested): M1 (empty set) accepts every
 *  producer; M2 (non-empty set) accepts only labeled producers in the set.
 *  Unlabeled producers pass ONLY in M1. Exported pure — the class delegates. */
export function wantsProducer(label: string | undefined, labels: ReadonlySet<string>): boolean {
  if (labels.size === 0) return true;
  return label !== undefined && labels.has(label);
}

/** O21-M3 transport-route classifier (unit-tested, RM11 refined form): M3 is
 *  NOT a third mode — it is the composition of an ISOLATED label (each such
 *  label gets its own dedicated recv transport, e.g. the teleop front camera)
 *  plus a SHARED group for everything else. An isolated label implicitly
 *  joins the subscription set (isolating a stream you do not subscribe to is
 *  meaningless). Everything not isolated rides the shared transport. */
export type TransportRoute = 'isolated' | 'shared' | 'ignore';
export function classifyProducerRoute(
  label: string | undefined,
  labels: ReadonlySet<string>,
  isolatedLabels: ReadonlySet<string>,
): TransportRoute {
  if (label !== undefined && isolatedLabels.has(label)) return 'isolated';
  const effective = labels.size === 0
    ? new Set([...isolatedLabels]) // M1 with isolation: only isolated labels are subscribed
    : labels;
  return wantsProducer(label, effective) ? 'shared' : 'ignore';
}

type StreamCallback = (stream: MediaStream, meta?: StreamMeta) => void;
type StatusCallback = (status: 'connecting' | 'connected' | 'playing' | 'stalled' | 'disconnected' | 'error') => void;
type MetricsCallback = (metrics: StreamMetrics) => void;
/// F2: consecutive zero-growth ticks (2s/tick) before declaring 'source offline' — ~6s, conservative for the slowest-fps stream and never earlier than any signaling self-heal.
const STALL_TICKS = 3;
// S5 (ruling 20④): LAT above this is shown as-is but flagged anomalous (weak-net),
// never erased to '—'. Heuristic threshold for "large"; refine with V6 weaknet runs.
const E2E_ANOMALY_MS = 300;
/// W2: first-frame round watchdog — 30s without a first frame counts as a failed round; restartStream gets at most 3 rounds, then 'source offline' waiting.
const PLAY_WATCHDOG_MS = 30000;
const PLAY_ROUNDS_MAX = 3;
/// PIT-76 observability: logT is silent by default (T1.2 debug-output cleanup); re-enable with the localStorage switch `mediaservo_sfu_debug=1`.
const SFU_DEBUG = typeof localStorage !== 'undefined' && localStorage.getItem('mediaservo_sfu_debug') === '1';

/// W4: error-code routing — auth/authorization family = terminal (the only legal source of the red banner); 4031 (permissions hot-editable, C33),
/// 5000 (SFU internal failure, typical during server restarts) and 5001 (gateway upstream switch, host-emitted via forwarding) = retryable.
/// P1/T1.2 intentional change (design §1): 4012 (control DC denial, F8 role-gate explicit rejection) joins the terminal family.
/// accountless-client-auth T0: 4013 (JWT presented but signature failed = auth-family terminal; red banner prompts re-login).
export function classifySfuError(code: number): 'terminal' | 'retry' {
  switch (code) {
    case 4000: case 4001: case 4002: case 4003: case 4010: case 4011: case 4012: case 4013: case 4101:
      return 'terminal';
    default:
      return 'retry';
  }
}
/// W1: exponential backoff sequence 1s→cap (default 30s) pure function; jitter is applied by the caller (assertable).
export function nextBackoff(attempt: number, cap = 30000): number {
  const base = Math.max(1, Math.floor(attempt));
  return Math.min(1000 * 2 ** (base - 1), cap);
}

export interface StreamMetrics {
  rtt: number;          // ms
  packetLoss: number;   // percentage
  fps: number;
  bitrate: number;      // kbps
  jitter: number;       // ms
  resolution: string;
  // v2 (web-stream-stats T4): codec diagnostics — merged from browser side + Host EncoderStatus reports
  decoderImplementation?: string;   // browser decoder (inbound-rtp; real Chrome has it, headless lacks it)
  decoderCodec?: string;            // fallback: getStats codec report mimeType (the format the browser actually decodes)
  codec?: string;                   // encode format (Host EncoderStatus, e.g. video/H264)
  encoderBackend?: string;          // Host backend requested value (auto/software/hardware...)
  encoderImplementation?: string;   // Host encoder actually in use (get_stats, e.g. OpenH264/libvpx)
  hostFps?: number;                 // Host outbound fps
  hostResolution?: string;          // Host encode resolution
  avgEncodeMs?: number;             // v3 (encode-time-stats T4): Host average encode time per frame (ms/frame)
  /** V60/B1: average time a frame waits in the jitter buffer (ms/emitted frame).
   *  Excludes network transit; undefined until the second sample. */
  playoutMs?: number;
  /** V60/B1: average decode time (ms/frame), same definition as the native
   *  QoE `avg_decode_ms`; undefined until the second sample. */
  avgDecodeMs?: number;
  /** S5 (ruling 24B): unified-trailer end-to-end latency, capture -> decoded
   *  delivery (ms). undefined when no valid sample (show '—', never 0). */
  e2eMs?: number;
  /** S5: true when e2eMs is a fresh valid sample; false → '—'. */
  e2eValid?: boolean;
  /** S5 (ruling 20④): weak-net/anomaly flag — value shown as-is, marked, not erased. */
  e2eAnomaly?: boolean;
}

export class SfuConsumerClient {
  private ws: WebSocket | null = null;
  private closed = false;  // PIT-50: no reconnect after close() (StrictMode double-mount race)
  // P1 core swap: the media plane belongs to mediasoup-client (Transport provides getStats/connectionstatechange).
  private device: Device | null = null;
  private transport: MsTransport | null = null;
  /** O21: consumers keyed by producer_id (one room hosts N producers; RM9). The
   *  legacy `consumer` field below stays as the FIRST-stream pointer for the
   *  single-stream surfaces (metrics/watchdog/onTrack compatibility). */
  private consumers = new Map<string, { consumer: Consumer; kind: string; label?: string }>();
  private consumer: Consumer | null = null;
  // v2 (web-stream-stats fix): dual-source merged accumulator — getStats and encoder_status alternated
  // overwrote each other and made the panel flicker (values one second, "-" the next); merged uniformly before the callback
  private mergedMetrics: StreamMetrics | null = null;
  // bitrate delta computation: treating cumulative bytesReceived as an instantaneous value was the unit-error root cause
  private lastBytes = 0;
  // V60/B1: cumulative baselines for the playout/decode deltas. Reset with the
  // stream lifecycle so a swap never carries the previous stream's counters.
  private lastDecodeTime = 0;
  private lastFramesDecoded = 0;
  private lastJbDelay = 0;
  private lastJbEmitted = 0;
  private mutedTicks = 0; // H1: consecutive muted tick counter (2s tick)
  // F2: media freshness watchdog (second pillar of the double guarantee — no fake LIVE even if signaling is fully lost)
  private playingSeen = false;
  /** Server-assigned peer identity for this connection (room_joined.peer_id). */
  private selfPeerId: string | null = null;
  /** Fires once the server tells us who we are (before any producer arrives). */
  onJoined: ((peerId: string) => void) | null = null;

  /** Server-assigned peer id, or undefined before room_joined. */
  get peerId(): string | undefined {
    return this.selfPeerId ?? undefined;
  }

  /** S0: dialect version negotiated with the server (room_joined.protocol; default = 1 for old servers). */
  private negotiatedProtocol = 1;

  /** Public read surface of the S0 negotiation result (consumed by control-DC capability bits / the S0.5 resume gate). */
  get negotiated(): number {
    return this.negotiatedProtocol;
  }
  private stallTicks = 0;
  private stalled = false;
  // W1/W2: resilience state-machine fields
  private playTimer: ReturnType<typeof setTimeout> | null = null;
  private playRounds = 0;
  private waitingForProducer = false;
  private reconnecting = false;
  private lastTs = 0;
  private onTrack: StreamCallback;
  private onStatus: StatusCallback;
  private onMetrics: MetricsCallback;
  private transportId: string | null = null;
  /** SFU mode flag: set as soon as startPlay sends create_web_rtc_transport —
      legacy P2P negotiation broadcasts in the room (sdp/rtc_ice_candidate) are always silently ignored. */
  private sfuMode = false;
  // PIT-65: unique SFU peer_id per connection — multiple pages sharing a peer_id make SfuManager recv_transports overwrite each other
  private sfuPeerId: string;
  private transportResolver: ((params: TransportCreated) => void) | null = null;
  // P1 core-swap RPC single-shot side channel (consumed first by handleMessage; one in-flight request at a time — negotiation is inherently serial):
  private capsResolver: ((caps: unknown) => void) | null = null;
  private consumeResolver: ((msg: { consumer_id: string; producer_id: string; kind: string; rtp_parameters: unknown }) => void) | null = null;
  /** H1: producer_closed self-heal re-entry guard (broadcast storms/consecutive messages restart only once). */
  private restarting = false;
  private metricsTimer: ReturnType<typeof setInterval> | null = null;
  // PIT-76: first-frame/render timestamp observability — timed from startPlay (SFU_DEBUG switch, silent by default)
  private t0 = 0;
  private logT(msg: string): void {
    if (!SFU_DEBUG) return;
    const t = performance.now();
    console.info(`[T+${Math.round(t - this.t0)}ms] ${msg}`);
  }

  /** producer-label (§12-1 device room + stream label): only consume producers whose label is in the set.
   *  O21: upgraded from the single expectedLabel to a set — empty set = M1 (consume EVERY producer in
   *  the room, RM9 one-device-one-room); non-empty = M2 (selective subscription by label set).
   *  isolatedLabels (O21-M3): each such label gets a DEDICATED recv transport (teleop front camera
   *  isolation) and implicitly joins the subscription set; everything else rides the shared transport. */
  private labels: ReadonlySet<string> = new Set();
  private isolatedLabels: ReadonlySet<string> = new Set();
  private pendingProducer: { producer_id: string; kind: string; label?: string; peer_id?: string } | null = null;
  /** P3-3: floor-frame delegation hook (see constructor options). */
  private floorDelegate: ((data: string) => boolean) | null = null;
  /**
   * V59: roster frames (`room_peers` / `peer_joined` / `peer_left` / `room_leave`)
   * are NOT floor frames, so they never reached `onFloorFrame` and the channel
   * page could not list anybody but itself. This hook gives them an exit.
   */
  private presenceDelegate: ((data: string) => void) | null = null;
  /** B4 probe: optional sink for the negotiated abs-capture-time extension. */
  private captureTimeProbe: ((ms: number) => void) | null = null;
  // S5: unified-trailer LAT inputs. trailerFrames from the probe worker (rtp -> capture us);
  // mstpSamples from MediaStreamTrackProcessor decoded delivery. Bounded ring buffers.
  private trailerFrames: { rtp: number; captureUs: bigint }[] = [];
  private mstpSamples: { ts: number; at: number }[] = [];
  private mstpStop: (() => void) | null = null;
  private probeFocused = false;
  private probeSlotHeld = false;
  // V7 (ruling 19): LAT probe default-on for visible tiles, opt-out via msr_latency_off=1.
  // Decoupled from the verbose captureTime logging flag (onCaptureTime).
  private latencyEnabled = typeof localStorage === 'undefined' || localStorage.getItem('msr_latency_off') !== '1';
  private get probeWanted(): boolean { return this.captureTimeProbe !== null || this.latencyEnabled; }
  /** P4-5: TURN/STUN servers injected into the transport-window PCs (scoped
   *  patch, see withIceServers). Empty/undefined = LAN default, no patching. */
  private iceServers: RTCIceServer[] | undefined = undefined;
  /** O21-M3: dedicated recv transport per isolated label (lazy-created on its
   *  first new_producer; torn down with the shared transport on restart). */
  private isolatedTransports = new Map<
    string,
    { transport: MsTransport; transportId: string }
  >();

  constructor(
    private serverUrl: string,
    private roomId: string,
    private token: string,
    callbacks: {
      onTrack: StreamCallback;
      onStatus: StatusCallback;
      onMetrics: MetricsCallback;
    },
    options?: {
      expectedLabel?: string;
      labels?: string[];
      isolatedLabels?: string[];
      /** P4-5: TURN/STUN servers (from GET /api/admin/ice-servers) injected
       *  into the transport-window RTCPeerConnection (scoped patch). */
      iceServers?: RTCIceServer[];
      /** P3-3 voice app: floor_* frames on the consumer connection delegate
       *  here FIRST (return true = consumed; false = legacy handling). The
       *  dispatch console uses this to feed FloorClient.handleWire. */
      onFloorFrame?: (data: string) => boolean;
      /** Roster/presence frames (identity included only for dispatch scope). */
      onPresence?: (data: string) => void;
      /** B4 probe: read the negotiated abs-capture-time extension from encoded
       *  video frames (RTCRtpScriptTransform). Enabled only by a debug flag. */
      onCaptureTime?: (ms: number) => void;
      /** S5/V7 (ruling 19): this tile is the focused/zoomed one -> reserved probe
       *  priority; non-focused tiles fall back to no probe when over CPU budget. */
      probeFocused?: boolean;
    },
  ) {
    this.onTrack = callbacks.onTrack;
    this.onStatus = callbacks.onStatus;
    this.onMetrics = callbacks.onMetrics;
    this.floorDelegate = options?.onFloorFrame ?? null;
    this.presenceDelegate = options?.onPresence ?? null;
    this.captureTimeProbe = options?.onCaptureTime ?? null;
    this.probeFocused = options?.probeFocused ?? false;
    if (options?.labels?.length) this.labels = new Set(options.labels);
    else if (options?.expectedLabel) this.labels = new Set([options.expectedLabel]);
    if (options?.isolatedLabels?.length) this.isolatedLabels = new Set(options.isolatedLabels);
    if (options?.iceServers?.length) this.iceServers = options.iceServers;
    // PIT-65: unique SFU peer_id per connection (pages sharing a peer_id → SfuManager transports overwrite each other)
    this.sfuPeerId = `${this.roomId}-consumer-${Math.random().toString(36).slice(2, 8)}`;
  }

  async connect(): Promise<void> {
    this.closed = false;  // PIT-50: reset the closed flag on every connect
    this.onStatus('connecting');

    // W1: detach the old socket and its onclose-reconnect semantics before connecting — prevents the old socket from re-triggering reconnect oscillation after a successful reconnect.
    if (this.ws) {
      try {
        this.ws.onclose = null;
        this.ws.onerror = null;
        this.ws.onmessage = null;
        this.ws.close();
      } catch { /* noop */ }
      this.ws = null;
    }

    const protocol = this.serverUrl.startsWith('wss:') ? 'wss:' : 'ws:';
    const host = this.serverUrl.replace(/^wss?:\/\//, '');
    const wsUrl = `${protocol}//${host}/ws`;

    // Auth: JWT via the sec-websocket-protocol subprotocol (RFC 6455 tokens cannot contain spaces — no "Bearer " prefix allowed)
    // PIT-49: browser subprotocol = raw JWT; the server parser accepts a "Bearer " prefix for compatibility
    // fail-closed (accountless-client-auth T4; PIT-171-family hardcoded-value cleanup): no token = no connection;
    // the old 'mediaservo-dev' shared-PSK fallback is retired — browser-side auth = login credentials are the only path; the server's
    // T0 semantics (PSK reserved for host/link clients that truly hold a key) are aligned.
    // Browser sessions authenticate via the HttpOnly session cookie (no token in JS);
    // SDK/CLI callers may still pass an explicit bearer token as the subprotocol.
    this.ws = this.token ? new WebSocket(wsUrl, [this.token]) : new WebSocket(wsUrl);

    const authPromise = new Promise<void>((resolve, reject) => {
      this.ws!.onopen = () => {
        // JWT goes via the sec-websocket-protocol subprotocol; no PSK frame to send
      };
      this.ws!.onmessage = (event) => {
        try {
          const msg = JSON.parse(event.data);
          if (msg.code === 0 || msg.type === 'error' && msg.code === 0) {
            this.onStatus('connected');
            resolve();
          } else if (typeof msg.code === 'number' && msg.code !== 0) {
            // W4: handshake-phase errors — auth/authorization family = terminal (retrying is pointless); 5000/5001 family = keep waiting for ack (Auth timeout 10s backstops the reconnect)
            if (classifySfuError(msg.code) === 'terminal') {
              reject(new Error(`sfu-terminal:${msg.code}`));
            }
          }
        } catch (err) {
          console.warn('SfuClient: auth message parse failed', err);
          // Non-JSON message, skip
        }
      };
      this.ws!.onerror = () => reject(new Error('WS error'));
      setTimeout(() => reject(new Error('Auth timeout')), 10000);
    });
    await authPromise;

    // Set up signaling message handler
    this.ws.onmessage = (event) => {
      this.handleMessage(event.data);
    };

    // Join room
    this.ws.send(JSON.stringify({
      type: 'room_join',
      room_id: this.roomId,
      peer_role: 'consumer',
      protocol: SIGNALING_PROTOCOL_VERSION, // S0.5/S2: declare this endpoint's dialect ceiling (v5 = on-demand; server negotiates the min)
    }));

    // Reconnect on WS close
    this.ws.onclose = () => {
      if (this.closed) return;  // PIT-50: no reconnect after close()
      this.onStatus('disconnected');
      this.stopMetrics();
      this.reconnect();
    };
  }

  async startPlay(): Promise<void> {
    this.sfuMode = true; // entering the SFU flow: all later-arriving sdp/ice broadcasts are ignored
    if (!this.ws) throw new Error('Not connected');

    this.t0 = performance.now();
    this.logT('startPlay: Device.load(routerRtpCapabilities)');

    // Core-swap step one: pull router caps from the P1.1 server surface → Device.load (official negotiation order, C18;
    // the old hardcoded-PT videoRtpCapabilities surface dies here). Failures share the negotiation-failure path → round engine.
    // The probe forces abs-capture-time: Chrome knows it but defaults it to
    // "stopped", so the offer omits it and no capture time ever arrives.
    this.device = new Device(
      this.probeWanted
        ? { forcedRtpExtensions: { [ABS_CAPTURE_TIME_URI]: true } as never }
        : undefined,
    );
    try {
      const caps = await this.rpcRouterRtpCapabilities();
      await this.device.load({ routerRtpCapabilities: caps as never });
    } catch (err) {
      this.device = null;
      const m = String((err as Error)?.message ?? err);
      if (m.startsWith('sfu-terminal:')) { this.device = null; throw err; }
      this.logT(`Device.load failed → advance round: ${m}`);
      void this.playDeadlineHit();
      return;
    }

    // O21: shared recv transport via the extracted setupTransport chain (M3
    // isolated labels reuse the same chain lazily, one transport per label).
    this.armPlayWatchdog(); // W2: first-frame round deadline
    const shared = await this.setupTransport();
    if (!shared) {
      this.logT('SFU create got no response → advance round');
      void this.playDeadlineHit();
      return;
    }

    this.logT('received web_rtc_transport_created, id: ' + shared.transportId);
    this.transport = shared.transport;
    this.transportId = shared.transportId;

    // transport ready: queued producers (arrived before the transport) are consumed immediately; later new_producer goes through handleMessage.
    if (this.pendingProducer) {
      const p = this.pendingProducer;
      this.pendingProducer = null;
      void this.consumeProducer(p.producer_id, p.kind, p.label, undefined, p.peer_id);
    }
  }

  /** O21 label-filter predicate — delegates to the exported pure wantsProducer
   *  (M1 empty set accepts all; M2 non-empty set = label membership; unlabeled
   *  producers pass ONLY in M1). Unit-tested at the module level. */
  private wantsProducer(label: string | undefined): boolean {
    return wantsProducer(label, this.labels);
  }

  /** O21-M3/O21: create ONE recv transport (shared or per-isolated-label) —
   *  the full server-create → option-mapping → device.createRecvTransport
   *  chain with per-instance connect/state handlers. `this.transport`/
   *  `this.transportId` are NOT touched here (the caller decides which slot
   *  this transport fills). Returns null on no-response (round advance). */
  private async setupTransport(): Promise<{
    transport: MsTransport;
    transportId: string;
  } | null> {
    const device = this.device;
    if (!device) return null;
    const sfuPromise = new Promise<TransportCreated | null>((r) => { this.transportResolver = r; });
    this.logT('sending create_web_rtc_transport');
    this.ws!.send(JSON.stringify({ type: 'create_web_rtc_transport', room_id: this.roomId, peer_id: this.sfuPeerId, direction: 'recv' }));
    const sfuResult = await Promise.race([
      sfuPromise,
      new Promise<null>((r) => setTimeout(() => r(null), 3000)),
    ]);
    this.transportResolver = null;
    if (!sfuResult) {
      this.logT('SFU create got no response');
      return null;
    }
    this.logT('received web_rtc_transport_created, id: ' + sfuResult.transport_id);
    const transportId = sfuResult.transport_id;
    const transport = withIceServers(this.iceServers, () =>
      device.createRecvTransport({
        id: sfuResult.transport_id,
        iceParameters: mapIceParameters(sfuResult.ice_parameters),
        iceCandidates: mapIceCandidates(sfuResult.ice_candidates ?? []) as never,
        dtlsParameters: mapDtlsParameters(sfuResult.dtls_parameters),
        // sctpParameters omitted — P1 has no browser SFU-DC (the control plane joins with the P2 host-controller migration).
        // Chromium 151 still needs the legacy flag for a receiver script
        // transform to receive frames (measured; the probe is opt-in).
        ...(this.probeWanted
          ? { additionalSettings: { encodedInsertableStreams: true } as never }
          : {}),
      }),
    );
    // PIT-64 observability surface (headless debugging): expose the transport under the debug switch.
    if (SFU_DEBUG) ((window as unknown as { __sfuTransports?: MsTransport[] }).__sfuTransports ??= []).push(transport);

    // The 'connect' event = mediasoup-client generates the local DTLS fingerprint (the old hand-spliced-answer fingerprint-extraction PIT-56 debt dies).
    transport.on('connect', ({ dtlsParameters }, ok, fail) => {
      this.logT(`transport connect (${transportId}) → connect_web_rtc_transport`);
      const ws = this.ws;
      if (!ws || ws.readyState !== WebSocket.OPEN) { fail(new Error('ws closed')); return; }
      ws.send(JSON.stringify({
        type: 'connect_web_rtc_transport',
        room_id: this.roomId,
        peer_id: this.sfuPeerId,
        transport_id: transportId,
        dtls_parameters: {
          fingerprints: dtlsParameters.fingerprints.map((f) => ({ algorithm: f.algorithm, value: f.value })),
          role: dtlsParameters.role,
        },
      }));
      ok();
    });
    // ICE/DTLS aggregate state (semantics-equivalent migration from the old pc.oniceconnectionstatechange)
    let iceEver = false; // ever-connected marker — distinguishes "initial connect failed" from "dropped after connecting"
    transport.on('connectionstatechange', (state) => {
      this.logT(`connectionstatechange (${transportId}) = ${state}`);
      if (state === 'connected') iceEver = true;
      if (state === 'failed') {
        this.onStatus(iceEver ? 'disconnected' : 'error');
        this.stopMetrics();
      } else if (state === 'disconnected' && iceEver) {
        // ignore transients before the connection completes — the 30s connect watchdog backstops
        this.onStatus('disconnected');
        this.stopMetrics();
      }
    });
    return { transport, transportId };
  }

  /** O21-M3: lazy-create the dedicated transport for one isolated label. */
  private async ensureIsolatedTransport(
    label: string,
  ): Promise<{ transport: MsTransport; transportId: string } | null> {
    const existing = this.isolatedTransports.get(label);
    if (existing) return existing;
    const created = await this.setupTransport();
    if (!created) return null;
    this.isolatedTransports.set(label, created);
    return created;
  }

  /** get_router_rtp_capabilities → router_rtp_capabilities single-shot side channel (routed by handleMessage). */
  private rpcRouterRtpCapabilities(): Promise<unknown> {
    const ws = this.ws;
    if (!ws) return Promise.reject(new Error('Not connected'));
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => { this.capsResolver = null; reject(new Error('router caps timeout')); }, 5000);
      this.capsResolver = (caps) => { clearTimeout(timer); this.capsResolver = null; resolve(caps); };
      ws.send(JSON.stringify({ type: 'get_router_rtp_capabilities', room_id: this.roomId }));
    });
  }

  /** consume request + consumed response (server Consumer parameters land) → local transport.consume attaches the track
   *  (the negotiation completion point = the old ontrack semantic anchor). rtp_capabilities uses the Device negotiation result —
   *  the old PIT-55 hand-spliced full-codec-field debt dies with the core swap. */
  private async consumeProducer(
    producerId: string,
    kind: string,
    label?: string,
    tr?: { transport: MsTransport; transportId: string },
    peerId?: string,
  ): Promise<void> {
    const transport = tr?.transport ?? this.transport;
    const transportId = tr?.transportId ?? this.transportId;
    const device = this.device;
    const ws = this.ws;
    if (!transport || !device || !ws) return;
    this.logT(`sending consume (producer=${producerId})`);
    const result = await new Promise<{ consumer_id: string; producer_id: string; kind: string; rtp_parameters: unknown } | 'timeout'>((resolve) => {
      const timer = setTimeout(() => { this.consumeResolver = null; resolve('timeout'); }, 8000);
      this.consumeResolver = (msg) => { clearTimeout(timer); this.consumeResolver = null; resolve(msg); };
      ws.send(JSON.stringify({
        type: 'consume',
        room_id: this.roomId,
        peer_id: this.sfuPeerId,
        transport_id: transportId,
        producer_id: producerId,
        kind,
        rtp_capabilities: device.rtpCapabilities,
      }));
    });
    if (result === 'timeout') {
      this.logT('consume timeout → advance round');
      if (!this.playingSeen && !this.restarting && !this.waitingForProducer) void this.playDeadlineHit();
      return;
    }
    try {
      const consumer = await transport.consume({
        id: result.consumer_id,
        producerId: result.producer_id,
        kind: result.kind as 'audio' | 'video',
        rtpParameters: result.rtp_parameters as RtpParameters,
      });
      // O21: book-keep per producer; the FIRST stream keeps the legacy
      // single-consumer pointer (metrics/watchdog/onTrack compatibility).
      this.consumers.set(producerId, { consumer, kind, label });
      if (!this.consumer) this.consumer = consumer;
      if (kind === 'video' && this.probeWanted && !this.probeSlotHeld) {
        // V7 (ruling 19): one probe slot per client (metrics track the first stream);
        // focused tile has priority. Guard prevents multi-producer/reconnect over-acquire.
        if (probeBudget.acquire(this.probeFocused)) {
          this.probeSlotHeld = true;
          this.attachCaptureProbe(consumer);
          this.attachMstp(consumer.track);
        }
      }
      this.clearPlayWatchdog();
      this.playRounds = 0;
      this.waitingForProducer = false;
      const firstStream = !this.playingSeen;
      this.playingSeen = true;
      this.stalled = false;
      this.stallTicks = 0;
      this.onTrack(new MediaStream([consumer.track]), { producerId, label, peerId });
      this.onStatus('playing');
      if (firstStream) this.startMetrics();
    } catch (err) {
      console.warn('SfuClient: transport.consume failed', err);
      if (!this.playingSeen && !this.restarting) void this.playDeadlineHit();
    }
  }

  /** v2: merged metrics reporting — partial fields overwrite only their own keys, never reset the others (flicker fix) */
  private emitMetrics(partial: Partial<StreamMetrics>): void {
    this.mergedMetrics = { ...(this.mergedMetrics ?? { rtt: 0, packetLoss: 0, fps: 0, bitrate: 0, jitter: 0, resolution: '' }), ...partial };
    this.onMetrics(this.mergedMetrics);
    // V6 field logging: DEFAULT ON (opt-out msr_latency_log='0') so field weaknet
    // capture is never forgotten. Structured JSON for offline analysis.
    if (typeof localStorage === 'undefined' || localStorage.getItem('msr_latency_log') !== '0') {
      const m = this.mergedMetrics;
      console.info('[latency-log]', JSON.stringify({
        kind: 'web_metrics', ts: Date.now(), room: this.roomId,
        e2e_ms: m.e2eMs ?? null, e2e_valid: m.e2eValid ?? false, e2e_anomaly: m.e2eAnomaly ?? false,
        rtt_ms: m.rtt, loss_pct: m.packetLoss, jitter_ms: m.jitter, fps: m.fps, kbps: m.bitrate, res: m.resolution,
      }));
    }
  }

  handleMessage(data: string): void {
    try {
      // V59: presence frames have no other exit (they are not floor_* and the
      // legacy chain below has no case for them).
      if (
        this.presenceDelegate &&
        (data.includes('"room_peers"') ||
          data.includes('"peer_joined"') ||
          data.includes('"peer_left"') ||
          data.includes('"room_leave"'))
      ) {
        this.presenceDelegate(data);
      }
      // P3-3: floor frames delegate first (consumed = the delegate owns them;
      // the if/else chain below never sees floor_* types).
      if (this.floorDelegate && data.includes('"floor_') && this.floorDelegate(data)) return;
      const msg = JSON.parse(data);

      // S0: store the negotiation result (missing protocol = v1) — read point for control-DC / (future) resume gating.
      if (msg.type === 'room_joined') {
        if (typeof msg.protocol === 'number') this.negotiatedProtocol = msg.protocol;
        // The SERVER assigns the identity (`<room>-<username>-<rand>`); our local
        // sfuPeerId is only a transport key and must not be shown as "you".
        if (typeof msg.peer_id === 'string') {
          this.selfPeerId = msg.peer_id;
          this.onJoined?.(msg.peer_id);
        }
      }

      // RPC single-shot side channel takes priority (caps/consumed) — removed immediately after consumption.
      if (msg.type === 'router_rtp_capabilities' && this.capsResolver) { this.capsResolver(msg.capabilities); return; }
      if (msg.type === 'consumed' && this.consumeResolver) { this.consumeResolver(msg); return; }

      if (msg.type === 'web_rtc_transport_created' && this.transportResolver) {
        this.transportResolver({
          transport_id: msg.transport_id,
          ice_parameters: msg.ice_parameters,
          dtls_parameters: msg.dtls_parameters,
          ice_candidates: msg.ice_candidates ?? [],
        });
        this.transportResolver = null;
      } else if (msg.type === 'new_producer') {
        // O21 (RM9): one room hosts N producers — filter by the label set (M1
        // accepts all), dedupe by producer_id, then consume each into the map.
        const label = typeof msg.label === 'string' ? msg.label : undefined;
        if (!this.wantsProducer(label)) {
          this.logT(`new_producer label=${label} not in filter set — ignored`);
          return;
        }
        if (this.consumers.has(msg.producer_id)) {
          this.logT(`new_producer producer=${msg.producer_id} already consumed — ignored`);
          return;
        }
        // W2: producer signal while in the 'source offline waiting' state → wake up and reopen the round budget (full re-negotiation, including late-join).
        if (this.waitingForProducer) {
          this.waitingForProducer = false;
          this.playRounds = 0;
          this.logT('new_producer → waking source-offline wait');
          void this.restartStream();
          return;
        }
        // O21-M3: route by label — isolated labels get a dedicated recv transport
        // (teleop front camera isolation); everything else rides the shared one.
        const route = classifyProducerRoute(label, this.labels, this.isolatedLabels);
        if (route === 'ignore') {
          this.logT(`new_producer label=${label} → ignore (route classifier)`);
          return;
        }
        if (route === 'isolated') {
          void (async () => {
            const tr = await this.ensureIsolatedTransport(label as string);
            if (!tr) {
              this.logT(`isolated transport for ${label} failed → advance round`);
              void this.playDeadlineHit();
              return;
            }
            await this.consumeProducer(msg.producer_id, msg.kind, label, tr, msg.peer_id);
          })();
          return;
        }
        if (this.transportId && this.transport) {
          void this.consumeProducer(msg.producer_id, msg.kind, label, undefined, msg.peer_id);
        } else {
          this.logT('new_producer before transport, queuing');
          this.pendingProducer = { producer_id: msg.producer_id, kind: msg.kind, label, peer_id: msg.peer_id };
        }
      } else if (msg.type === 'producer_closed') {
        // S4′: data-producer (remote-control DC domain) death is unrelated to the video stream — do not trigger a media-plane restart,
        // otherwise every cockpit/vehicle DC flip fake-restarts the whole dashboard.
        if (msg.kind === 'data') {
          this.logT('producer_closed(data) — unrelated to the media plane, ignored');
        } else if (this.consumers.has(msg.producer_id)) {
          // O21: per-consumer teardown — remove ONLY the dead stream (other
          // streams keep playing; no full restart storm). The surface flips to
          // 'stalled' when the last stream dies, and new_producer wakes it (W2).
          const dead = this.consumers.get(msg.producer_id);
          if (dead) {
            try { dead.consumer.close(); } catch { /* already closed */ }
            this.consumers.delete(msg.producer_id);
            this.logT(`producer_closed → consumer removed (${this.consumers.size} remain)`);
            if (this.consumers.size === 0) {
              this.consumer = null;
              this.playingSeen = false;
              this.waitingForProducer = true; // W2: wake on new_producer
              this.playRounds = 0;
              this.stopMetrics();
              this.onStatus('stalled');
            }
          }
        } else if ((this.sfuMode || this.waitingForProducer) && !this.closed && !this.restarting) {
          // producer id unknown to the map (torn down by a restart round already)
          // → legacy full-round behavior: re-join triggers the late-join replay.
          this.logT('producer_closed (unknown id) → auto resubscribe (refresh-free self-heal)');
          void this.restartStream();
        }
      } else if (msg.type === 'encoder_status') {
        // v2 (web-stream-stats T4): Host encoder status (room broadcast) → merged into metrics (browser fields untouched)
        this.emitMetrics({
          codec: msg.codec,
          encoderBackend: msg.encoder_backend,
          encoderImplementation: msg.encoder_implementation ?? undefined,
          hostFps: msg.frames_per_second,
          hostResolution: msg.frame_width && msg.frame_height ? `${msg.frame_width}x${msg.frame_height}` : undefined,
          avgEncodeMs: msg.avg_encode_ms ?? undefined,
        });
      } else if (msg.type === 'error' && msg.code === 0) {
        // transport_connected / RPC ack — negotiation cadence is driven by consumed/track; observation only here.
        this.logT('ack code:0 ' + msg.message);
      } else if (msg.type === 'error') {
        // W4 (C16 client compliance): server failures must not be silent — classification drives the state machine.
        const code = Number(msg.code) || 0;
        console.warn('SfuClient: error', code, msg.message);
        if (classifySfuError(code) === 'terminal') {
          this.clearPlayWatchdog();
          this.onStatus('error');
        } else if (!this.playingSeen && !this.waitingForProducer && !this.restarting) {
          this.logT(`retryable error ${code} → advance round`);
          void this.playDeadlineHit();
        }
      } else if (msg.type === 'sdp' || msg.type === 'rtc_ice_candidate' || msg.type === 'r_t_c_ice_candidate') {
        // After the all-SFU decision (2026-08-25) the server drops P2P relay — legacy negotiation broadcasts in the room are silently ignored (noise).
      }
    } catch (err) {
      console.warn('SfuClient: message handling failed', err);
    }
  }

  /** B4 probe: attach an encoded-frame transform that reports abs-capture-time.
   *  Read-only pass-through; the transform never mutates the frame. */
  private attachCaptureProbe(consumer: Consumer): void {
    const sink = this.captureTimeProbe; // may be null: LAT probe runs without verbose logging
    console.info('[captureProbe] attach');
    const Ctor = (globalThis as unknown as {
      RTCRtpScriptTransform?: new (worker: Worker) => unknown;
    }).RTCRtpScriptTransform;
    const receiver = (consumer as unknown as { rtpReceiver?: { transform?: unknown } }).rtpReceiver;
    if (!Ctor || !receiver) {
      console.warn('SfuClient: capture probe unavailable', Ctor ? 'receiver' : 'RTCRtpScriptTransform');
      return;
    }
    const code = `function parseTrailer(buf) {
      try {
        const u = new Uint8Array(buf); const n = u.length;
        if (n < 5) return null;
        if (u[n-4]!==0x4C||u[n-3]!==0x4B||u[n-2]!==0x54||u[n-1]!==0x53) return null;
        const tl = u[n-5]^0xFF; if (tl < 5 || tl > n) return null;
        const start = n - tl, end = n - 5; let pos = start, ts = null;
        while (pos + 2 <= end) {
          const tag = u[pos]^0xFF, len = u[pos+1]^0xFF; pos += 2;
          if (pos + len > end) break;
          if (tag===0x01 && len===8) { let v=0n; for (let i=0;i<8;i++) v=(v<<8n)|BigInt(u[pos+i]^0xFF); ts=v; }
          pos += len;
        }
        return ts;
      } catch (e) { return null; }
    }
    self.onrtctransform = (event) => {
      self.postMessage({ kind: 'transform' });
      try {
        const transformer = event.transformer;
        let first = true;
        transformer.readable.pipeThrough(new TransformStream({
          transform(frame, controller) {
            try {
              const meta = frame.getMetadata();
              if (first) {
                first = false;
                self.postMessage({ kind: 'first', keys: Object.keys(meta || {}), captureTime: meta && meta.captureTime });
              }
              if (meta && typeof meta.captureTime === 'number') self.postMessage(meta.captureTime);
              const ts = parseTrailer(frame.data);
              self.postMessage({ kind: 'frame', rtp: meta && meta.rtpTimestamp, cap: meta && meta.captureTime, trailerUs: ts === null ? null : ts.toString() });
            } catch (e) { self.postMessage({ kind: 'error', message: String(e) }); }
            controller.enqueue(frame);
          }
        })).pipeTo(transformer.writable).catch((e) => self.postMessage({ kind: 'pipe-error', message: String(e) }));
      } catch (e) {
        self.postMessage({ kind: 'handler-error', message: String(e) });
      }
    };`;
    const worker = new Worker(URL.createObjectURL(new Blob([code], { type: 'text/javascript' })));
    worker.onerror = (e) => console.info('[captureProbe] worker-error', e.message);
    worker.onmessage = (e: MessageEvent<number | { kind: string; rtp?: number; trailerUs?: string | null }>) => {
      if (typeof e.data === 'number') { if (sink) sink(e.data); return; }
      const d = e.data;
      if (d.kind === 'frame' && typeof d.rtp === 'number' && d.trailerUs != null) {
        this.trailerFrames.push({ rtp: d.rtp, captureUs: BigInt(d.trailerUs) });
        if (this.trailerFrames.length > 600) this.trailerFrames.shift();
      } else {
        console.info('[captureProbe]', JSON.stringify(d));
      }
    };
    try {
      receiver.transform = new Ctor(worker);
      console.info('[captureProbe] attached', Boolean(receiver.transform));
    } catch (e) {
      console.info('[captureProbe] error', String(e));
    }
  }

  // S5: decoded-frame delivery endpoint via MediaStreamTrackProcessor (before draw).
  // Coexists with the rendered video (tees the track); bounded ring buffer.
  private attachMstp(track: MediaStreamTrack): void {
    // Reset any prior stream's MSTP + buffers (stream swap), independent of metrics ticks.
    if (this.mstpStop) { this.mstpStop(); this.mstpStop = null; }
    this.trailerFrames = [];
    this.mstpSamples = [];
    const MSTP = (globalThis as unknown as {
      MediaStreamTrackProcessor?: new (init: { track: MediaStreamTrack }) => { readable: ReadableStream };
    }).MediaStreamTrackProcessor;
    if (!MSTP) return;
    try {
      const proc = new MSTP({ track });
      const reader = proc.readable.getReader();
      let stopped = false;
      this.mstpStop = () => { stopped = true; reader.cancel().catch(() => {}); };
      (async () => {
        for (;;) {
          const { value, done } = await reader.read();
          if (done || stopped) break;
          const f = value as { timestamp: number; close: () => void };
          this.mstpSamples.push({ ts: f.timestamp, at: performance.now() });
          if (this.mstpSamples.length > 600) this.mstpSamples.shift();
          f.close();
        }
      })().catch(() => {});
    } catch (e) {
      console.info('[mstp] attach failed', String(e));
    }
  }

  // startMetrics polls Transport.getStats() (= the underlying RTCPeerConnection raw report) every 2s
  private startMetrics(): void {
    this.stopMetrics();
    this.metricsTimer = setInterval(async () => {
      const transport = this.transport;
      if (!transport) return;
      // H1 backstop observability: producer dies mid-stream and ProducerClosed never arrives (H3 worker-notification silence) → warn after 10s of muted
      const track = this.consumer?.track;
      if (track?.muted) {
        this.mutedTicks++;
        if (this.mutedTicks === 5) console.warn('SfuClient: video track muted ≥10s — producer may have died with no ProducerClosed notification');
      } else {
        this.mutedTicks = 0;
      }
      try {
        const stats = await transport.getStats();
        let rtt = 0, packetsLost = 0, packetsReceived = 0, fps = 0, bitrate = 0, jitter = 0;
        let playout: number | undefined, avgDecode: number | undefined;
        let width = 0, height = 0, decoderImpl: string | undefined, decoderCodec: string | undefined;
        let growing = false; // F2: any byte growth this tick is a media-freshness signal
        const pendingInbound: (RTCInboundRtpStreamStats & { decoderImplementation?: string })[] = [];
        let pair: {
          currentRoundTripTime?: number;
          totalRoundTripTime?: number;
          responsesReceived?: number;
          nominated?: boolean;
        } | null = null;

        stats.forEach((report) => {
          if (report.type === 'candidate-pair' && report.state === 'succeeded') {
            // Prefer the nominated pair; otherwise keep the first succeeded one.
            const p = report as unknown as typeof pair;
            if (p && (!pair || p.nominated === true)) pair = p;
          }
          // v2 (decoder fix): headless shell inbound-rtp lacks the decoderImplementation field →
          // fall back to the codec report mimeType (the format the browser actually decodes)
          if (report.type === 'codec') {
            const mime = (report as unknown as { mimeType?: string }).mimeType;
            if (mime?.startsWith('video/')) decoderCodec = mime;
          }
          if (report.type === 'inbound-rtp' && report.kind === 'video') {
            // PIT-212 continued: two rows coexist (frozen old row + live row) — statically locking the first-seen id would lock onto the frozen row.
            // Dynamic row selection: only process rows whose timestamp is newer than the seen row with the same id, and across rows take the globally latest timestamp.
            // Simplified to two passes: collect first, then pick the row with the max timestamp.
            pendingInbound.push(report as RTCInboundRtpStreamStats & { decoderImplementation?: string });
            return;
          }
        });

        // Row selection (PIT-212 final form): measured — among multiple rows on one pc, the real video row's ssrc/id **changes on every sample**
        // (mediasoup dynamic demux), so id/ssrc/timestamp criteria all fail. Liveness criteria:
        // framesDecoded>0 first (only the truly-decoding row is >0); on equal liveness take the largest bytes (cumulative monotonic).
        let r: (RTCInboundRtpStreamStats & { decoderImplementation?: string }) | null = null;
        for (const cand of pendingInbound) {
          if (!r) { r = cand; continue; }
          const rLive = (r.framesDecoded || 0) > 0;
          const cLive = (cand.framesDecoded || 0) > 0;
          if (cLive && !rLive) { r = cand; continue; }
          if (cLive === rLive && (cand.bytesReceived || 0) > (r.bytesReceived || 0)) r = cand;
        }
        if (pair) rtt = rttMs(pair);
        if (r) {
          packetsLost = r.packetsLost || 0;
          packetsReceived = r.packetsReceived || 0;
          fps = r.framesPerSecond || 0;
          // v2 (unit fix): bitrate = byte delta / time window
          const bytes = r.bytesReceived || 0;
          const now = performance.now();
          if (this.lastTs > 0 && bytes >= this.lastBytes) {
            const elapsed = (now - this.lastTs) / 1000;
            if (elapsed > 0) bitrate = Math.round(((bytes - this.lastBytes) * 8) / elapsed / 1000); // kbps
          }
          if (bytes > this.lastBytes) growing = true;
          this.lastBytes = bytes;
          this.lastTs = now;
          jitter = Math.round((r.jitter || 0) * 1000);
          width = r.frameWidth || 0;
          height = r.frameHeight || 0;
          decoderImpl = r.decoderImplementation || undefined;
          // V60/B1: playout and decode deltas share this tick. Both are
          // "undefined on the first window" by construction (no baseline yet).
          const decodeTime = (r as RTCInboundRtpStreamStats & { totalDecodeTime?: number }).totalDecodeTime;
          const decoded = r.framesDecoded || 0;
          const jbDelay = (r as RTCInboundRtpStreamStats & { jitterBufferDelay?: number }).jitterBufferDelay;
          const jbEmitted = (r as RTCInboundRtpStreamStats & { jitterBufferEmittedCount?: number }).jitterBufferEmittedCount;
          if (typeof decodeTime === 'number') {
            const v = computeAvgDecodeMs(this.lastDecodeTime, this.lastFramesDecoded, decodeTime, decoded);
            if (v !== undefined) avgDecode = v;
            this.lastDecodeTime = decodeTime;
            this.lastFramesDecoded = decoded;
          }
          if (typeof jbDelay === 'number' && typeof jbEmitted === 'number') {
            const v = computePlayoutMs(this.lastJbDelay, this.lastJbEmitted, jbDelay, jbEmitted);
            if (v !== undefined) playout = v;
            this.lastJbDelay = jbDelay;
            this.lastJbEmitted = jbEmitted;
          }
        }

        const patch: Partial<StreamMetrics> = {
          rtt,
          packetLoss: packetsReceived > 0
            ? Math.max(0, Math.round((packetsLost / (packetsLost + packetsReceived)) * 10000) / 100)
            : 0,
          fps,
          bitrate,
          jitter,
          resolution: width && height ? `${width}x${height}` : 'unknown',
          decoderImplementation: decoderImpl,
          decoderCodec,
        };
        if (playout !== undefined) patch.playoutMs = playout;
        if (avgDecode !== undefined) patch.avgDecodeMs = avgDecode;
        // S5: unified-trailer LAT (capture -> decoded delivery), rtp anchor join (S3).
        if (this.probeWanted && this.trailerFrames.length > 0 && this.mstpSamples.length > 0) {
          const anchor = findAnchor(this.trailerFrames.map((f) => f.rtp), this.mstpSamples.map((m) => m.ts));
          if (anchor) {
            const sum = summarize(latencySamples(
              this.mstpSamples.map((m) => m.at),
              this.trailerFrames.map((f) => f.captureUs),
              performance.timeOrigin,
              anchor,
            ));
            if (sum.p50 != null) {
              patch.e2eMs = sum.p50;
              patch.e2eValid = true;
              patch.e2eAnomaly = sum.p50 > E2E_ANOMALY_MS; // weak-net large value: show as-is, flag (ruling 20④)
            } else {
              patch.e2eValid = false;
            }
          }
        }
        this.emitMetrics(patch);
        // F2: freshness verdict — STALL_TICKS consecutive zero-growth ticks → 'stalled' (source offline); growth resumes → 'playing'.
        if (this.playingSeen) {
          if (growing) {
            this.stallTicks = 0;
            if (this.stalled) { this.stalled = false; this.logT('media growth resumed → playing'); this.onStatus('playing'); }
          } else {
            this.stallTicks++;
            if (!this.stalled && this.stallTicks >= STALL_TICKS) {
              this.stalled = true;
              this.logT(`media ${STALL_TICKS * 2}s zero growth → source offline (stalled)`);
              this.onStatus('stalled');
            }
          }
        }
      } catch (err) {
        console.warn('SfuClient: getStats failed', err);
        // getStats() may fail; non-critical
      }
    }, 2000);
  }

  /** W2: first-frame watchdog arm/clear + round advance (shared entry for timeouts/retryable errors). */
  private armPlayWatchdog(): void {
    this.clearPlayWatchdog();
    this.playTimer = setTimeout(() => { void this.playDeadlineHit(); }, PLAY_WATCHDOG_MS);
  }
  private clearPlayWatchdog(): void {
    if (this.playTimer) { clearTimeout(this.playTimer); this.playTimer = null; }
  }
  /** W2: rounds exhausted → 'source offline (waiting for stream)': re-send one room_join to get the late-join replay
   *  (plugging the deadlock of "producer came online exactly inside the round window and the broadcast was missed"); later new_producer/producer_closed events wake it. */
  private async playDeadlineHit(): Promise<void> {
    if (this.closed || this.playingSeen || this.restarting || this.waitingForProducer) return;
    this.playRounds++;
    if (this.playRounds >= PLAY_ROUNDS_MAX) {
      this.waitingForProducer = true;
      this.ws?.send(JSON.stringify({ type: 'room_join', room_id: this.roomId, peer_role: 'consumer', protocol: SIGNALING_PROTOCOL_VERSION }));
      this.logT(`${PLAY_ROUNDS_MAX} consecutive rounds without a first frame → source offline (waiting for a stream to wake it)`);
      this.onStatus('stalled');
      return;
    }
    this.logT(`first-frame timeout (round ${this.playRounds}/${PLAY_ROUNDS_MAX}) → restartStream`);
    await this.restartStream();
  }

  /** V60/B1: a new stream starts with fresh cumulative baselines. The old
   *  lastBytes/lastTs were never reset with the stream lifecycle — a restart
   *  could carry the previous producer's counters into the first window. */
  private resetMetricBaselines(): void {
    this.lastBytes = 0;
    this.lastTs = 0;
    this.lastDecodeTime = 0;
    this.lastFramesDecoded = 0;
    this.lastJbDelay = 0;
    this.lastJbEmitted = 0;
    this.mergedMetrics = null;
  }

  private stopMetrics(): void {
    if (this.metricsTimer) {
      clearInterval(this.metricsTimer);
      this.metricsTimer = null;
    }
    this.resetMetricBaselines();
  }

  // S5/V7: tear down the LAT probe — stop MSTP, release the budget slot, clear buffers.
  // Called on restartStream (reconnect/self-heal) and close so acquire/release stay balanced.
  private teardownProbe(): void {
    if (this.mstpStop) { this.mstpStop(); this.mstpStop = null; }
    if (this.probeSlotHeld) { probeBudget.release(); this.probeSlotHeld = false; }
    this.trailerFrames = [];
    this.mstpSamples = [];
  }

  /**
   * W1: unlimited backoff reconnect — under multi-host stress the server crash-revive cycle (oxmgr backoff can reach minutes) must never leave a permanent red banner.
   *  Only two exits: unmount (closed) / auth terminal.*/
  async reconnect(): Promise<void> {
    if (this.reconnecting) return; // guard against double loops from concurrent onclose/retries
    this.reconnecting = true;
    try {
      let attempt = 0;
      while (!this.closed) {
        attempt++;
        const delay = nextBackoff(attempt) * (0.75 + Math.random() * 0.5); // jitter: prevents a thundering herd of 8 aligned tiles the instant the server revives
        this.logT(`reconnecting (attempt ${attempt}, ~${Math.round(delay)}ms)...`);
        await new Promise(r => setTimeout(r, delay));
        if (this.closed) return;
        this.onStatus('connecting');
        try {
          await this.connectAndDrive();
          return;
        } catch (err) {
          const m = String((err as Error)?.message ?? err);
          if (m.startsWith('sfu-terminal:')) {
            console.error('SfuClient: auth terminal, stopping retries:', m);
            this.onStatus('error');
            return;
          }
          console.warn(`SfuClient: reconnect attempt ${attempt} failed (keep retrying):`, m);
          // on connect failure, if the play-watchdog is not armed (no first frame in flight) → restart the round engine, preventing the "infinite connecting, no exit" deadlock
          if (!this.playTimer && !this.restarting) void this.playDeadlineHit();
          continue;
        }
      }
    } finally {
      this.reconnecting = false;
    }
  }

  /** W1: direct re-run — old-socket oscillation is already eliminated by "detach handlers + close" inside connect(); when the server is down,
   *  connect fails in milliseconds (onerror→WS error), when half-dead the Auth timeout is 10s; the backoff loop absorbs everything. */
  private async connectAndDrive(): Promise<void> {
    await this.connect();
    if (this.closed) return;
    this.logT('reconnected successfully');
    if (this.sfuMode) void this.restartStream();
    else void this.startPlay();
  }

  /**
   * H1: producer_closed self-heal — tear down the media plane (transport/device fully discarded and rebuilt) then re-run the complete startPlay
   * (equivalent to a page refresh, but invisible to the user). Re-sending room_join triggers the server late-join replay of existing
   * producers (otherwise, when the host finishes re-producing before us, there is no new_producer broadcast to receive).
   */
  private async restartStream(): Promise<void> {
    this.restarting = true;
    try {
      this.stopMetrics();
      this.teardownProbe();
      this.transport?.close();
      this.transport = null;
      this.device = null;
      this.consumer = null;
      this.transportId = null;
      this.pendingProducer = null;
      this.capsResolver = null;
      this.consumeResolver = null;
      // PIT-65: new peer_id — the old SfuPeer remnant was invalidated when the server-side producer died.
      this.sfuPeerId = `${this.roomId}-consumer-${Math.random().toString(36).slice(2, 8)}`;
      this.onStatus('connecting');
      if (!this.ws || this.ws.readyState !== WebSocket.OPEN) {
        await this.connect(); // the WS also dropped (rare) → do a full reconnect first
      }
      this.ws?.send(JSON.stringify({
        type: 'room_join', room_id: this.roomId, peer_role: 'consumer', protocol: SIGNALING_PROTOCOL_VERSION,
      }));
      this.playingSeen = false; this.stalled = false; this.stallTicks = 0; // F2: reset the watchdog for the new first frame
      this.waitingForProducer = false; // W2: proactively re-running exits the waiting state
      await this.startPlay();
    } catch (err) {
      const m = String((err as Error)?.message ?? err);
      if (m.startsWith('sfu-terminal:')) {
        console.error('SfuClient: restartStream auth terminal:', m);
        this.onStatus('error');
      } else {
        console.warn('SfuClient: restartStream failed (advancing round):', m);
        this.onStatus('connecting');
        // W2: failures also burn a round — executed in finally after restarting is cleared, preventing lost-event deadlocks
        setTimeout(() => { void this.playDeadlineHit(); }, 1000);
      }
    } finally {
      this.restarting = false;
    }
  }

  /** P3-3: send a floor command on the consumer connection (dispatch console
   *  mode_set/mute_set; the server derives the actor from THIS connection).
   *  No-op when disconnected. */
  sendFloorCommand(cmd: Record<string, unknown>): void {
    if (this.ws && this.ws.readyState === WebSocket.OPEN) this.ws.send(JSON.stringify(cmd));
  }

  /** O18: request a key frame on one of OUR consumers (media-plane; pass the
   *  producerId from StreamMeta — the consumer id is looked up internally).
   *  Useful to punch through a long GOP when a stream looks stale. No-op for
   *  unknown producers. */
  requestKeyFrame(producerId: string): void {
    const entry = this.consumers.get(producerId);
    if (!entry) {
      this.logT(`requestKeyFrame: no consumer for producer ${producerId}`);
      return;
    }
    if (this.ws && this.ws.readyState === WebSocket.OPEN) {
      this.ws.send(JSON.stringify({ type: 'request_key_frame', consumer_id: entry.consumer.id }));
    }
  }

  close(): void {
    this.closed = true;  // PIT-50: set the flag first to prevent onclose reconnect
    if (this.playTimer) { clearTimeout(this.playTimer); this.playTimer = null; } // W2: tear down the watchdog on unmount (prevents ghost rounds)
    this.stopMetrics();
    this.teardownProbe();
    this.transport?.close();
    this.transport = null;
    this.device = null;
    this.consumer = null;
    this.capsResolver = null;
    this.consumeResolver = null;
    this.ws?.close();
    this.ws = null;
    this.transportId = null;
    this.sfuPeerId = `${this.roomId}-consumer-${Math.random().toString(36).slice(2, 8)}`; // PIT-65
    this.transportResolver = null;
  }
}

/**
 * P1/T1.2 minimal uplink surface (the meeting-mic root; SDK prerequisite for the D270-R2 'meeting' acceptance):
 * send transport + produce(track). Server gate = account exemption in audio-* rooms (D-H11 revision / landed in P1.1).
 * Control-plane data-produce joins with the P2 host-controller SFU-DC migration (design §4) — out of scope for this class.
 */
export class SfuMicProducer {
  private ws: WebSocket | null = null;
  private transport: MsTransport | null = null;
  /** P4-5: TURN/STUN servers (scoped patch, see withIceServers). */
  private iceServers: RTCIceServer[] | undefined = undefined;
  /** The session peer id the server assigned at room_join (the FLOOR identity:
   *  grants/denials name THIS id — not the mic transport peer). */
  private sessionPeer: string | null = null;
  /** Response type key → one-shot resolver (enough for the serial auth/join/caps/transport/produced flow). */
  private pending = new Map<string, (m: Record<string, unknown>) => void>();
  /** P3-3 voice app: floor frames arriving on THIS connection (the same peer
   *  session as the mic producer — floor grants and the audio stream must
   *  share one peer identity). Set BEFORE produceAudio(); floor_* frames are
   *  routed here FIRST (route() never sees them). */
  onFloorFrame: ((data: string) => void) | null = null;
  /**
   * Fires as soon as `room_joined` gives us our peer id -- BEFORE a track is
   * produced. The channel view needs its own peer id to render the "you" row
   * even when no microphone exists (headless/LAN-over-http), where
   * `produceAudio` is never reached.
   */
  onJoined: ((peerId: string) => void) | null = null;

  /** P3-3: the session peer id (the floor actor identity; undefined until
   *  produceAudio ran and the server answered room_joined). */
  get sessionPeerId(): string | undefined {
    return this.sessionPeer ?? undefined;
  }

  constructor(
    private serverUrl: string,
    private roomId: string,
    private token: string,
    options?: {
      /** P4-5: TURN/STUN servers (from GET /api/admin/ice-servers) injected
       *  into the transport-window RTCPeerConnection (scoped patch). */
      iceServers?: RTCIceServer[];
    },
  ) {
    if (options?.iceServers?.length) this.iceServers = options.iceServers;
  }

  private rpcWait<T>(type: string, map: (m: Record<string, unknown>) => T, ms = 8000): Promise<T> {
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => { this.pending.delete(type); reject(new Error(`${type} timeout`)); }, ms);
      this.pending.set(type, (m) => { clearTimeout(timer); this.pending.delete(type); resolve(map(m)); });
    });
  }

  private route(m: Record<string, unknown>): void {
    // error code:0 = ack (transport_connected/produced are exceptions — produced is its own type); terminal errors interrupt the in-flight RPC.
    if (m.type === 'error' && Number(m.code) !== 0 && classifySfuError(Number(m.code)) === 'terminal') {
      for (const [, cb] of this.pending) { void cb; }
      this.pending.clear(); // semantics: callers perceive it via timeout/throw (this class's flow is short; the timeout form is accepted)
    }
    const type = String(m.type ?? '');
    const cb = this.pending.get(type);
    if (cb) { this.pending.delete(type); cb(m); }
  }

  /** Full uplink chain: auth → join → caps → load → send transport → produce(track). */
  async produceAudio(track: MediaStreamTrack): Promise<void> {
    const protocol = this.serverUrl.startsWith('wss:') ? 'wss:' : 'ws:';
    const host = this.serverUrl.replace(/^wss?:\/\//, '');
    const ws = new WebSocket(`${protocol}//${host}/ws`, this.token ? [this.token] : []);
    this.ws = ws;
    ws.onmessage = (ev) => {
      try {
        const raw = String(ev.data);
        if (this.onFloorFrame && raw.includes('"floor_')) { this.onFloorFrame(raw); return; }
        this.route(JSON.parse(raw));
      } catch { /* ignore non-JSON */ }
    };
    const send = (m: Record<string, unknown>) => ws.send(JSON.stringify(m));
    await new Promise<void>((resolve, reject) => {
      ws.onopen = () => resolve();
      ws.onerror = () => reject(new Error('WS error'));
      setTimeout(() => reject(new Error('mic connect timeout')), 10000);
    });
    const peerId = `${this.roomId}-mic-${Math.random().toString(36).slice(2, 8)}`;
    await this.rpcWait('error', () => true, 10000); // auth ack (code:0 authenticated)
    send({ type: 'room_join', room_id: this.roomId, peer_role: 'consumer', protocol: SIGNALING_PROTOCOL_VERSION });
    const joined = await this.rpcWait('room_joined', (m) => ({ peer_id: String(m.peer_id ?? '') }));
    this.sessionPeer = joined.peer_id;
    this.onJoined?.(joined.peer_id);
    const capsP = this.rpcWait('router_rtp_capabilities', (m) => m.capabilities);
    send({ type: 'get_router_rtp_capabilities', room_id: this.roomId });
    const device = new Device();
    await device.load({ routerRtpCapabilities: (await capsP) as never });

    const createdP = this.rpcWait('web_rtc_transport_created', (m) => m);
    send({ type: 'create_web_rtc_transport', room_id: this.roomId, peer_id: peerId, direction: 'send' });
    const created = await createdP;
    const transport = withIceServers(this.iceServers, () =>
      device.createSendTransport({
        id: String(created.transport_id),
        iceParameters: mapIceParameters(created.ice_parameters as WireIceParams),
        iceCandidates: mapIceCandidates((created.ice_candidates ?? []) as WireIceCandidate[]) as never,
        dtlsParameters: mapDtlsParameters(created.dtls_parameters as WireDtlsParams),
      } as never),
    );
    this.transport = transport;
    transport.on('connect', ({ dtlsParameters }, ok, fail) => {
      if (ws.readyState !== WebSocket.OPEN) { fail(new Error('ws closed')); return; }
      send({
        type: 'connect_web_rtc_transport', room_id: this.roomId, peer_id: peerId,
        transport_id: String(created.transport_id),
        dtls_parameters: {
          fingerprints: dtlsParameters.fingerprints.map((x) => ({ algorithm: x.algorithm, value: x.value })),
          role: dtlsParameters.role,
        },
      });
      ok();
    });
    transport.on('produce', ({ kind, rtpParameters }, cb, errCb) => {
      if (ws.readyState !== WebSocket.OPEN) { errCb(new Error('ws closed')); return; }
      this.rpcWait('produced', (m) => { cb({ id: String(m.producer_id) }); return true; })
        .catch((err: Error) => errCb(err));
      send({
        type: 'produce', room_id: this.roomId, peer_id: peerId,
        transport_direction: kind === 'audio' ? 'send' : 'send',
        transport_id: String(created.transport_id),
        kind, rtp_parameters: rtpParameters as Record<string, unknown>,
      });
    });
    await transport.produce({ track });
  }

  /** P3-3: send a floor command on the mic connection (same peer session as
   *  the producer — the server derives the floor actor from THIS connection).
   *  No-op before produceAudio(). */
  sendFloorCommand(cmd: Record<string, unknown>): void {
    if (this.ws && this.ws.readyState === WebSocket.OPEN) this.ws.send(JSON.stringify(cmd));
  }

  /** Un-mic (idempotent): close the transport hosting the producer plus the WS — if meeting P4a needs finer granularity, switch to producer.pause(). */
  close(): void {
    this.transport?.close();
    this.transport = null;
    if (this.ws) { this.ws.onmessage = null; this.ws.close(); this.ws = null; }
    this.pending.clear();
  }
}

/**
 * P4-5: scoped RTCIceServer injection for the transport window. mediasoup-
 * client handlers create their RTCPeerConnection from the global constructor
 * and expose no ICE surface of their own — patching the global for the
 * synchronous create*Transport call is the standard workaround. Merges with
 * any caller-provided config and restores the original synchronously in
 * `finally`; empty/undefined servers = LAN default, no patching at all.
 */
export function withIceServers<T>(iceServers: RTCIceServer[] | undefined, fn: () => T): T {
  if (!iceServers?.length) return fn();
  const servers: RTCIceServer[] = iceServers; // captured: the closure loses the narrowing above
  const w = window as unknown as { RTCPeerConnection?: unknown };
  const Real = w.RTCPeerConnection as any; // eslint-disable-line @typescript-eslint/no-explicit-any
  class Patched extends Real {
    // eslint-disable-next-line @typescript-eslint/no-explicit-any
    constructor(cfg?: any) {
      super({ ...(cfg ?? {}), iceServers: [...(cfg?.iceServers ?? []), ...servers] });
    }
  }
  w.RTCPeerConnection = Patched;
  try {
    return fn();
  } finally {
    w.RTCPeerConnection = Real;
  }
}
