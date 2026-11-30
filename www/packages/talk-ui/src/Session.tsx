// ChannelSession (talk-app T11): the level-2 session view -- hold-to-talk
// against one room. Media follows the voice-app pattern: the mic track is
// produced EARLY and the SERVER pauses it unless this peer holds the floor
// (floor_producer_paused) -- so PTT is floor request/release only; the audio
// hardware never lies. Hold countdown comes from the REST floor limits
// (dispatch scope). Receiving others = SfuConsumerClient + audio elements.
import { useEffect, useMemo, useRef, useState } from 'react';
import {
  FloorClient,
  ReplayBuffer,
  SfuConsumerClient,
  SfuMicProducer,
  getToken,
  mixStreams,
  type FloorServerEvent,
} from '@mediaservo/client';
import { Confirm, StatusGlyph } from '@mediaservo/react';
import { MON_CAP, useRoomScan } from './scan';

export interface ChannelSessionProps {
  roomId: string;
  /** Max hold seconds from the REST floor limits (dispatch scope). */
  holdSecs?: number;
  /** Roster presence from the board's BoardStore (peer_id -> presence). */
  roster?: Record<string, { peer_id: string; username?: string; role?: string; device_id?: string }>;
  onBack?: () => void;
  /** All managed talk rooms (drives the scan listener, MON_CAP cap). */
  scanRooms?: string[];
  /** T9: upload a retained clip (explicit consent happens in the modal). */
  onRetain?: (clip: Blob) => Promise<unknown>;
  className?: string;
}

/**
 * V58: the SFU clients append `/ws` themselves (`${protocol}//${host}/ws`), so
 * this must return the bare origin. It used to return `.../ws`, which produced
 * `ws://host/ws/ws` and every channel-page socket failed the handshake -- the
 * roster and floor frames therefore never arrived.
 */
function wsUrlFor(): string {
  const origin = typeof location !== 'undefined' ? location.origin : '';
  return origin.replace(/^http/, 'ws');
}

const selfGranted = (grants: string[], self: string | undefined) =>
  Boolean(self && grants.includes(self));

/** Prototype `exclusive` / `hybrid` -> plain words (wire values unchanged). */
const modeLabel = (mode: string): string =>
  mode === 'exclusive' ? 'Solo' : mode === 'hybrid' ? 'Multi' : mode;

/** `m:ss` for the hold countdown. */
const fmtHold = (secs: number): string =>
  `${Math.floor(secs / 60)}:${String(secs % 60).padStart(2, '0')}`;

/**
 * V55 (intercom-board ruling 1): the mic is only reachable from a SECURE
 * context. Opening the console at http://<lan-ip>:8080 leaves
 * `navigator.mediaDevices` undefined, and touching it threw a raw TypeError
 * that the session rendered as `microphone unavailable: Cannot read ...`.
 */
export const MIC_INSECURE_HINT =
  'Microphone needs a secure page: open this console via https:// or http://localhost (LAN IP over http is blocked by the browser).';

export function micBlockedReason(): string | null {
  if (!window.isSecureContext) return MIC_INSECURE_HINT;
  if (!navigator.mediaDevices?.getUserMedia) {
    return 'This browser does not expose microphone capture (navigator.mediaDevices is missing).';
  }
  return null;
}

/** Request the mic, or throw a message a human can act on. */
async function requestMic(): Promise<MediaStream> {
  const blocked = micBlockedReason();
  if (blocked) throw new Error(blocked);
  return navigator.mediaDevices.getUserMedia({ audio: true });
}

/** Turn a getUserMedia failure into an actionable sentence. */
export function describeMicFailure(e: unknown): string {
  const name = e instanceof DOMException ? e.name : '';
  if (name === 'NotAllowedError') return 'Microphone permission denied — allow it in the browser site settings, then reload.';
  if (name === 'NotFoundError') return 'No microphone found on this device.';
  if (name === 'NotReadableError') return 'The microphone is busy (another app is using it).';
  const msg = e instanceof Error ? e.message : String(e);
  return msg.startsWith('Microphone') || msg.startsWith('This browser') ? msg : `microphone unavailable: ${msg}`;
}

export function ChannelSession({
  roomId,
  holdSecs = 30,
  onBack,
  scanRooms,
  onRetain,
  className = '',
}: ChannelSessionProps) {
  const [selfPeer, setSelfPeer] = useState<string | undefined>(undefined);
  /** The MIC connection's peer id — the identity that sends floor commands. */
  const [floorPeer, setFloorPeer] = useState<string | undefined>(undefined);
  const [grants, setGrants] = useState<string[]>([]);
  const [mode, setMode] = useState<string>('exclusive');
  const [denied, setDenied] = useState<string | null>(null);
  const [members, setMembers] = useState<
    { peer_id: string; username?: string; role?: string; device_id?: string }[]
  >([]);
  const [now, setNow] = useState(() => Date.now());
  const [live, setLive] = useState(false);
  const [soundOn, setSoundOn] = useState(true);
  const [volume, setVolume] = useState(0.9);
  const [mutedPeers, setMutedPeers] = useState<string[]>([]);
  /** V60: synthetic tone playback (null = silent). */
  const [synth, setSynth] = useState<null | { kind: 'hold' | 'timed'; endsAt?: number }>(null);
  /** V60: grant peer id -> audio source, from the floor snapshot. */
  const [grantSources, setGrantSources] = useState<Record<string, string>>({});
  const [dispatchScope, setDispatchScope] = useState(false);
  /** V58: queue depth (only present in dispatch-scoped snapshots). */
  const [queueLen, setQueueLen] = useState(0);
  const [replayRecording, setReplayRecording] = useState(false);
  const [replayEnabled, setReplayEnabled] = useState(true); // drives the Recordings tab toggle
  const [retainOpen, setRetainOpen] = useState(false);
  const [retainMsg, setRetainMsg] = useState<string | null>(null);
  const [scanOn, setScanOn] = useState(false);
  /** V58: channel-page tab. Only Floor is wired; the rest say "not connected". */
  const [tab, setTab] = useState<'floor' | 'rec' | 'comms' | 'diag'>('floor');
  /** V58: per-participant listen volume (local only, keyed by wire peer id). */
  const [peerVol, setPeerVol] = useState<Record<string, number>>({});
  /** V58: the wire peer that owns each delivered producer (per-row volume). */
  const peerOfProducer = useRef(new Map<string, string | undefined>());
  /** V58: armed emergency insert = { at } with a 150ms floor between clicks. */
  const [emergArm, setEmergArm] = useState<number | null>(null);
  const [emergMsg, setEmergMsg] = useState<string | null>(null);

  const micRef = useRef<SfuMicProducer | null>(null);
  const floorRef = useRef<FloorClient | null>(null);
  const consumerRef = useRef<SfuConsumerClient | null>(null);
  const heldAtRef = useRef<number | null>(null);
  const audioEls = useRef(new Map<string, HTMLAudioElement>());
  const audioCtxRef = useRef<AudioContext | null>(null);
  const volumeRef = useRef(0.9);
  /** V58: per-peer listen volume, mirrored in a ref so onTrack (which runs
   *  outside React's render) can apply the current value to a new element. */
  const peerVolumeRef = useRef<Record<string, number>>({});
  const soundOnRef = useRef(true);
  const selfPeerRef = useRef<string | undefined>(undefined);
  const floorPeerRef = useRef<string | undefined>(undefined);
  /** V60 mix bus: produced track = mic + this oscillator (gain 0 until a tone). */
  const toneRef = useRef<{ ctx: AudioContext; gain: GainNode } | null>(null);
  const synthTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  /** A duration/hold pressed before the grant arrived; starts on `holding`. */
  const pendingSynth = useRef<null | { kind: 'hold' | 'timed'; secs?: number }>(null);
  const wasHoldingRef = useRef(false);
  const grantsLatest = useRef<string[]>([]);
  const replayRef = useRef<ReplayBuffer | null>(null);
  const mixRef = useRef<ReturnType<typeof mixStreams>>(null);
  const wsUrl = useMemo(() => wsUrlFor(), []);
  useRoomScan(scanRooms ?? [], roomId, scanOn, wsUrl);

  // short synthesized cues (no assets; WebAudio lazily created -- browsers
  // require a user gesture before audio may sound, so cues before the first
  // interaction stay silent by design)
  const cue = (kind: 'granted' | 'lost' | 'denied' | 'join') => {
    if (!soundOnRef.current) return;
    try {
      if (!audioCtxRef.current) audioCtxRef.current = new AudioContext();
      const ctx = audioCtxRef.current;
      if (ctx.state === 'suspended') void ctx.resume();
      const t = ctx.currentTime;
      const tones =
        kind === 'granted'
          ? [[880, 0], [1320, 0.12]]
          : kind === 'lost'
            ? [[660, 0], [440, 0.14]]
            : kind === 'denied'
              ? [[220, 0]]
              : [[700, 0]];
      for (const [freq, at] of tones) {
        const osc = ctx.createOscillator();
        const gain = ctx.createGain();
        osc.type = kind === 'denied' ? 'square' : 'sine';
        osc.frequency.value = freq;
        gain.gain.setValueAtTime(0.001, t + at);
        gain.gain.linearRampToValueAtTime(0.08, t + at + 0.02);
        gain.gain.exponentialRampToValueAtTime(0.001, t + at + 0.22);
        osc.connect(gain).connect(ctx.destination);
        osc.start(t + at);
        osc.stop(t + at + 0.24);
      }
    } catch {
      /* audio unavailable -- cues are best-effort */
    }
  };

  const holding = selfGranted(grants, floorPeer ?? selfPeer);
  const holdLeft =
    holding && heldAtRef.current !== null
      ? Math.max(0, Math.ceil(holdSecs - (now - heldAtRef.current) / 1000))
      : null;

  // 1s tick for the hold countdown
  useEffect(() => {
    const t = setInterval(() => setNow(Date.now()), 500);
    return () => clearInterval(t);
  }, []);

  // media + floor wiring (voice FieldPage pattern: produce early, the SERVER
  // pauses the track unless this peer holds the floor; floor frames ride the
  // producer ws, the consumer ws delegates to the same FloorClient).
  useEffect(() => {
    const token = getToken() ?? '';
    let disposed = false;
    const mic = new SfuMicProducer(wsUrl, roomId, token);
    micRef.current = mic;
    // The floor identity is THIS connection (it sends floor_request). Capture it
    // as soon as room_joined delivers it: waiting for produce to resolve missed
    // the case where the join lands later, and the page then rendered the holder
    // as a stranger (V59 P1 M2).
    mic.onJoined = (pid) => {
      floorPeerRef.current = pid;
      setFloorPeer(pid);
      if (!selfPeerRef.current) {
        selfPeerRef.current = pid;
        setSelfPeer(pid);
      }
    };
    const floor = new FloorClient({
      send: (cmd) => mic.sendFloorCommand(cmd),
      roomId,
      onEvent: (ev: FloorServerEvent) => {
        const applyGrants = (g: string[]) => {
          grantsLatest.current = g;
          setGrants(g);
        };
        if (ev.type === 'floor_granted') applyGrants(ev.grants);
        else if (ev.type === 'floor_state') {
          applyGrants(ev.snapshot.grants);
          const sources: Record<string, string> = {};
          ev.snapshot.grants.forEach((id, i) => {
            const src = ev.snapshot.grant_sources?.[i];
            if (src) sources[id] = src;
          });
          setGrantSources(sources);
          setMode(ev.snapshot.mode);
          setMutedPeers(ev.snapshot.muted);
          // The queue rides only in dispatch-scoped snapshots (server pruning).
          // A base-state broadcast (V60) legitimately omits it, so scope may only
          // be granted here, never revoked — otherwise one broadcast would disable
          // dispatch-only controls (Emergency insert) mid-session.
          if (ev.snapshot.queue !== undefined) {
            setDispatchScope(true);
            setQueueLen(ev.snapshot.queue.length);
          }
        } else if (ev.type === 'floor_idle') applyGrants([]);
        if (ev.type === 'floor_denied') {
          setDenied(ev.reason);
          cue('denied');
        }
        // self-centric cues (refs: the closure predates state updates)
        const nowHolding = selfGranted(grantsLatest.current, floorPeerRef.current ?? selfPeerRef.current);
        if (nowHolding && !wasHoldingRef.current) cue('granted');
        if (!nowHolding && wasHoldingRef.current) cue('lost');
        wasHoldingRef.current = nowHolding;
      },
    });
    floorRef.current = floor;
    // Roster parsing is shared: it must work on the CONSUMER connection too,
    // because the mic connection needs real hardware (absent on LAN-over-http)
    // and then no roster would ever arrive.
    const handleWire = (data: string): boolean => {
      if (data.includes('"peer_joined"')) cue('join');
      if (data.includes('"room_peers"')) {
        try {
          const m = JSON.parse(data) as {
            peers?: { peer_id: string; username?: string; role?: string; device_id?: string }[];
          };
          if (Array.isArray(m.peers)) setMembers(m.peers);
        } catch {
          /* ignore */
        }
      }
      floor.handleWire(data);
      return true;
    };
    mic.onFloorFrame = (data: string) => {
      handleWire(data);
    };
    void (async () => {
      // V60: the microphone is OPTIONAL. One mixed bus (mic, when present + the
      // tone oscillator) is the only track we produce, so a machine with no mic
      // can still put a synthetic tone in the room — the whole point of the
      // feature — and a real mic behaves exactly as before.
      let micStream: MediaStream | null = null;
      try {
        micStream = await requestMic();
      } catch (e) {
        if (disposed) return;
        setDenied(describeMicFailure(e));
      }
      if (disposed) return;
      try {
        const busCtx = new AudioContext();
        const busDest = busCtx.createMediaStreamDestination();
        if (micStream) busCtx.createMediaStreamSource(micStream).connect(busDest);
        const osc = busCtx.createOscillator();
        const toneGain = busCtx.createGain();
        osc.frequency.value = 440;
        toneGain.gain.value = 0;
        osc.connect(toneGain).connect(busDest);
        osc.start();
        await busCtx.resume().catch(() => undefined);
        toneRef.current = { ctx: busCtx, gain: toneGain };
        await mic.produceAudio(busDest.stream.getAudioTracks()[0]);
        floor.resync();
        if (micStream) mixRef.current?.add(micStream);
        // The floor identity is the MIC connection (it sends floor_request), and
        // it is a different peer id than the consumer connection that joins
        // first. Keeping only the first id made the page render "someone else is
        // talking" while you held the floor (V59 P1 M2).
        if (mic.sessionPeerId) {
          floorPeerRef.current = mic.sessionPeerId;
          setFloorPeer(mic.sessionPeerId);
          if (!selfPeerRef.current) {
            selfPeerRef.current = mic.sessionPeerId;
            setSelfPeer(mic.sessionPeerId);
          }
        }
        setLive(true);
      } catch (e) {
        // Producer itself failed: floor control still works (the server grants,
        // then its no-producer grace revokes). Keep the session live and honest.
        setDenied(describeMicFailure(e));
        setLive(true);
      }
    })();
    const consumer = new SfuConsumerClient(
      wsUrl,
      roomId,
      token,
      {
      onTrack: (stream, meta) => {
        mixRef.current?.add(stream);
        const key = meta?.producerId ?? `unknown-${Math.random()}`;
        // V58: remember which peer owns this producer so the participant row's
        // slider can drive exactly this audio element.
        peerOfProducer.current.set(key, meta?.peerId);
        let el = audioEls.current.get(key);
        if (!el) {
          el = document.createElement('audio');
          el.autoplay = true;
          const own = meta?.peerId ? peerVolumeRef.current[meta.peerId] : undefined;
          el.volume = own !== undefined ? own : volumeRef.current;
          el.srcObject = stream;
          document.body.appendChild(el);
          el.style.display = 'none';
          audioEls.current.set(key, el);
        }
      },
      onStatus: () => {},
      onMetrics: () => {},
    },
      {
        // floor frames delegate to the same FloorClient (P3-3 seam, voice
        // DispatchPage pattern) -- generation filtering dedupes both feeds.
        onFloorFrame: handleWire,
        // Roster frames are not floor frames: without this the participant list
        // only ever contained "you" (V59 P3, found by M7).
        onPresence: handleWire,
      },
    );
    consumerRef.current = consumer;
    // (re-attach right before connect in case the constructor path differs)
    consumer.onJoined = (pid: string) => {
      if (disposed) return;
      selfPeerRef.current = pid;
      setSelfPeer(pid);
    };
    void (async () => {
      try {
        await consumer.connect();
        await consumer.startPlay();
      } catch {
        /* receive side degrades gracefully; PTT is independent */
      }
    })();
    // T7 replay rolling buffer (K3/K5/K9): mixes mic + remote audio into one
    // recorder; WIPED on exit by cleanup below (privacy default). Separate
    // from the T9 evidence buffer by design.
    const mix = mixStreams();
    if (mix) {
      mixRef.current = mix;
      const replay = new ReplayBuffer({ seconds: 60 });
      replayRef.current = replay;
      replay.onStateChange = () => setReplayRecording(replay.recording);
      try {
        replay.attach(mix.stream);
      } catch {
        /* MediaRecorder unavailable -- the toggle renders guarded */
      }
    }
    return () => {
      disposed = true;
      mic.close();
      replayRef.current?.detach(); // cleared on exit (K9)
      mixRef.current?.close();
      for (const [, el] of audioEls.current) el.remove();
      audioEls.current.clear();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps -- roomId fixed per view
  }, [roomId, wsUrl]);

  const press = () => {
    if (synth) return; // synthetic and PTT are mutually exclusive
    heldAtRef.current = Date.now();
    setDenied(null);
    floorRef.current?.request();
  };
  const releasePress = () => {
    heldAtRef.current = null;
    floorRef.current?.release();
  };

  const replayNow = () => {
    const clip = replayRef.current?.exportClip(15_000);
    if (!clip) return;
    const url = URL.createObjectURL(clip);
    const audio = new Audio(url);
    audio.onended = () => URL.revokeObjectURL(url);
    audio.onerror = () => URL.revokeObjectURL(url);
    void audio.play().catch(() => URL.revokeObjectURL(url));
  };

  // keyboard PTT: hold Space (keydown w/o repeat), release on keyup; Esc = back
  useEffect(() => {
    const down = (e: KeyboardEvent) => {
      if (e.code === 'Space' && !e.repeat && live) {
        e.preventDefault();
        press();
      }
      if (e.code === 'Escape' && onBack) onBack();
    };
    const up = (e: KeyboardEvent) => {
      if (e.code === 'Space' && live) {
        e.preventDefault();
        releasePress();
      }
    };
    window.addEventListener('keydown', down);
    window.addEventListener('keyup', up);
    return () => {
      window.removeEventListener('keydown', down);
      window.removeEventListener('keyup', up);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps -- press/release close over refs
  }, [live, onBack]);


  // --- V58 derived view state (prototype channel screen) -------------------
  const youHold = holding;
  const otherHolder = grants.find((g) => g !== (floorPeer ?? selfPeer)) ?? null;
  const synthLeft = synth?.endsAt ? Math.max(0, Math.ceil((synth.endsAt - now) / 1000)) : null;
  /** The other holder's audio source (V60 marker from the snapshot). */
  const otherIsSynthetic = otherHolder ? grantSources[otherHolder] === 'synthetic' : false;
  const holderName = synth || otherIsSynthetic
    ? 'Synthetic audio'
    : youHold
    ? 'You · transmitting'
    : otherHolder
      ? `${peerLabel(otherHolder)} · transmitting`
      : 'No one transmitting';
  const subText = youHold
    ? 'you are transmitting'
    : otherHolder
      ? `${peerLabel(otherHolder)} speaking`
      : 'floor free';
  // The join snapshot excludes the joiner by contract (server sends every OTHER
  // peer), so self must be added back or a solo channel reads "0 participants".
  // One row per PERSON. A web client opens two connections (listening + producing)
  // and the roster lists both, so listing connections made one human appear twice
  // and disagree with the board's "N in room" (deduped by identity server-side).
  // `ids` keeps every connection of that person: floor grants land on one of them
  // and mute must reach all of them.
  const people = new Map<
    string,
    { peer_id: string; ids: string[]; username?: string; role?: string; device_id?: string }
  >();
  for (const m of members) {
    if (m.peer_id === selfPeer) continue;
    const key = m.username ?? m.device_id ?? m.peer_id;
    const seen = people.get(key);
    if (seen) seen.ids.push(m.peer_id);
    else people.set(key, { ...m, ids: [m.peer_id] });
  }
  const rows = [
    ...(selfPeer
      ? [
          {
            peer_id: selfPeer,
            ids: [selfPeer],
            username: 'you',
            role: 'you',
            device_id: undefined as string | undefined,
          },
        ]
      : []),
    ...people.values(),
  ];
  const listening = rows.length;

  /** Display name for a peer id, falling back to the id itself. */
  function peerLabel(peerId: string): string {
    const m = members.find((x) => x.peer_id === peerId);
    return m?.username ?? m?.device_id ?? peerId;
  }

  /** Initials chip, prototype `.p-ini` (30x30 r6). */
  const initials = (peerId: string): string => {
    const m = members.find((x) => x.peer_id === peerId);
    const base = m?.username ?? m?.device_id ?? peerId;
    const parts = base.replace(/[._-]+/g, ' ').trim().split(/\s+/);
    const s2 = parts.length > 1 ? parts[0][0] + parts[1][0] : base.slice(0, 2);
    return s2.toUpperCase();
  };

  /** V58: local-only per-participant volume (never sent to the server). */
  const setPeerVolume = (peerId: string, v: number) => {
    peerVolumeRef.current[peerId] = v;
    setPeerVol((cur) => ({ ...cur, [peerId]: v }));
    for (const [key, el] of audioEls.current) {
      if (peerOfProducer.current.get(key) === peerId) el.volume = v;
    }
  };

  // ── V60 synthetic audio (tone) ───────────────────────────────────────────
  const toneOn = (on: boolean) => {
    const t = toneRef.current;
    if (t) t.gain.gain.setTargetAtTime(on ? 0.05 : 0, t.ctx.currentTime, 0.01);
  };
  const stopSynth = (release: boolean) => {
    if (synthTimer.current) {
      clearTimeout(synthTimer.current);
      synthTimer.current = null;
    }
    toneOn(false);
    setSynth(null);
    if (release) floorRef.current?.release();
  };
  const startSynth = (kind: 'hold' | 'timed', secs?: number) => {
    toneOn(true);
    if (kind === 'timed' && secs) {
      setSynth({ kind: 'timed', endsAt: Date.now() + secs * 1000 });
      synthTimer.current = setTimeout(() => stopSynth(true), secs * 1000);
    } else {
      // Hold is capped so a stuck pointer cannot occupy the floor forever.
      setSynth({ kind: 'hold' });
      synthTimer.current = setTimeout(() => stopSynth(true), 10_000);
    }
  };
  /**
   * Press a synthetic control. The countdown starts on GRANT (not on the click):
   * if the floor is busy we queue and play only when the server promotes us.
   */
  const beginSynth = (kind: 'hold' | 'timed', secs?: number) => {
    if (!live) return;
    if (holding) {
      startSynth(kind, secs);
      return;
    }
    pendingSynth.current = { kind, secs };
    // The marker travels with the request so the room can see it is not a voice.
    floorRef.current?.request(undefined, undefined, 'synthetic');
  };
  // Grant arrived after a synthetic press -> play now. Floor lost -> silence.
  useEffect(() => {
    if (holding && pendingSynth.current) {
      const p = pendingSynth.current;
      pendingSynth.current = null;
      startSynth(p.kind, p.secs);
    }
    if (!holding && synth) stopSynth(false);
    // eslint-disable-next-line react-hooks/exhaustive-deps -- refs + synth are read once per transition
  }, [holding]);
  // A hold ends on pointerup anywhere (the button itself may already be disabled).
  useEffect(() => {
    if (synth?.kind !== 'hold') return;
    const up = () => stopSynth(true);
    window.addEventListener('pointerup', up);
    return () => window.removeEventListener('pointerup', up);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [synth]);

  /** V58: two-click emergency insert, with a 150ms floor between clicks so a
   *  double-click cannot fire it (user ruling 2026-11-27). */
  const emergencyClick = () => {
    const t = Date.now();
    if (emergArm !== null && t - emergArm >= 150 && t - emergArm <= 3000) {
      setEmergArm(null);
      setEmergMsg(null);
      floorRef.current?.request(undefined, true);
      return;
    }
    setEmergArm(t);
    setEmergMsg('Click again within 3s to confirm');
  };
  const armed = emergArm !== null && Date.now() - emergArm <= 3000;
  useEffect(() => {
    if (emergArm === null) return;
    const t = setTimeout(() => {
      setEmergArm(null);
      setEmergMsg(null);
    }, 3000);
    return () => clearTimeout(t);
  }, [emergArm]);

  const backBtn = onBack ? (
    <button type="button" className="msr-chan-back" onClick={onBack} title="Back to board (Esc)" aria-label="back to the board">
      <svg className="msr-ic" viewBox="0 0 24 24" aria-hidden="true"><path d="M15 5l-7 7 7 7" /></svg>
    </button>
  ) : null;

  return (
    <div className={['msr-chan', className].filter(Boolean).join(' ')}>
      {/* ---- channel head (prototype .chan-head: 60px, r10, pad 12/16) ---- */}
      <div className="msr-chan-head">
        {backBtn}
        <div className="msr-chan-id">
          <div className="msr-chan-title">{roomId}</div>
          <div className="msr-chan-sub">
            {modeLabel(mode)} · {listening} in room
          </div>
        </div>
        <span className="msr-chan-spacer" />
        <span className={`msr-mode-chip mode-${modeLabel(mode).toLowerCase()}`}>{modeLabel(mode)}</span>
        <button
          type="button"
          className="msr-enc-tag"
          disabled
          title="Not available: the server does not report media encryption state"
        >
          <svg className="msr-ic" viewBox="0 0 24 24" aria-hidden="true">
            <rect x="4" y="10" width="16" height="10" rx="2" />
            <path d="M8 10V7a4 4 0 0 1 8 0v3" />
          </svg>
          encrypted
        </button>
        <button
          type="button"
          className="msr-chip-btn"
          disabled
          title="Not available: no server-side recording store (the 15s replay buffer is local, see Recordings)"
        >
          Enable replay buffer
        </button>
        <span className="msr-chan-timer">
          {synth
            ? `${fmtHold(synthLeft ?? 0)} · ${synthLeft ?? 0}s left`
            : youHold
              ? `${fmtHold(holdLeft ?? 0)} · ${holdLeft ?? 0}s left`
              : '--:--'}
        </span>
      </div>

      {/* ---- stage (prototype .chan-stage: avatar | name | wave | PTT | hint) ---- */}
      <div className={`msr-chan-stage${youHold ? ' is-talking' : ''}`}>
        <div className={`msr-chan-avatar${youHold ? ' is-talking' : ''}`} aria-hidden="true">
          {youHold ? 'YOU' : otherHolder ? initials(otherHolder) : '—'}
        </div>
        <div className="msr-chan-stage-text">
          <div className="msr-chan-name">{holderName}</div>
          <div className="msr-chan-stage-sub">
            {synth
              ? `${synthLeft !== null ? `${synthLeft}s · ` : ''}not your microphone`
              : otherIsSynthetic
                ? peerLabel(otherHolder ?? '')
                : subText}{' '}
            · {listening} in room
          </div>
        </div>
        <div className={`msr-chan-wave${youHold || synth ? ' is-live' : ''}`} aria-hidden="true">
          {Array.from({ length: 12 }).map((_, k) => <i key={k} />)}
        </div>
        <span className="msr-chan-spacer" />
        <button
          type="button"
          className={`msr-chan-ptt${youHold ? ' is-on-air' : ''}`}
          aria-pressed={youHold}
          onPointerDown={press}
          onPointerUp={releasePress}
          onPointerLeave={youHold ? releasePress : undefined}
          disabled={!live || Boolean(synth)}
          aria-disabled={!live || Boolean(synth)}
          title={
            synth
              ? 'synthetic audio is playing — it ends on its own'
              : live
                ? undefined
                : 'connecting — mic and floor are being set up'
          }
        >
          <svg className="msr-ic" viewBox="0 0 24 24" aria-hidden="true">
            <rect x="9" y="3" width="6" height="11" rx="3" />
            <path d="M5 11a7 7 0 0 0 14 0M12 18v3" />
          </svg>
          {youHold ? 'ON AIR' : 'Hold to talk'}
        </button>
        <div className="msr-chan-hint">
          Hold the button or Space to talk · release to yield · Esc back to board
          {otherHolder && mode === 'exclusive' ? ` · floor held by ${peerLabel(otherHolder)}` : ''}
        </div>
      </div>

      {/* V60: synthetic source row (Tone only in v1; the slot stays for Clip). */}
      <div className="msr-synth" role="group" aria-label="synthetic audio">
        <span className="msr-synth-src" title="Only Tone in v1; Clip (TTS / WAV) is the next source">
          Tone
        </span>
        {[1, 3, 5].map((secs) => (
          <button
            key={secs}
            type="button"
            className="msr-chip-btn"
            disabled={!live || holding}
            title={
              !live ? 'connecting' : holding ? 'release the microphone first' : `Play a ${secs}s tone`
            }
            onClick={() => beginSynth('timed', secs)}
          >
            {secs}s
          </button>
        ))}
        <button
          type="button"
          className={`msr-chip-btn${synth?.kind === 'hold' ? ' on' : ''}`}
          aria-pressed={synth?.kind === 'hold'}
          disabled={!live || (holding && synth?.kind !== 'hold')}
          title={
            !live
              ? 'connecting'
              : holding && synth?.kind !== 'hold'
                ? 'release the microphone first'
                : 'Press and hold to play a tone (max 10s)'
          }
          onPointerDown={() => beginSynth('hold')}
        >
          Hold
        </button>
        <span className="msr-synth-hint">
          {synth ? (synthLeft !== null ? `playing · ${synthLeft}s` : 'playing…') : 'no microphone needed'}
        </span>
      </div>

      {/* V58 ruling 5: the mic problem is one non-blocking line, not a banner. */}
      {denied && (
        <p className="msr-chan-cue" role="status" title={denied}>
          {denied}
        </p>
      )}

      {/* ---- columns: participants | side panel ---- */}
      <div className="msr-chan-cols">
        <div className="msr-part-list">
          <div className="msr-part-head">Participants · {listening}</div>
          {rows.map((m) => {
            const isSelf = m.peer_id === selfPeer;
            const isHeld = m.ids.some((id) => grants.includes(id));
            // A person is muted only when every one of their connections is.
            const isMuted = m.ids.every((id) => mutedPeers.includes(id));
            const vol = peerVol[m.peer_id] ?? 0.7;
            return (
              <div className={`msr-part-row${isHeld ? ' is-speaking' : ''}`} key={m.peer_id} data-peer={m.peer_id}>
                <span className="msr-p-ini">{isSelf ? 'ME' : initials(m.peer_id)}</span>
                <span className="msr-p-name">
                  <b>{isSelf ? 'you' : (m.username ?? m.device_id ?? m.peer_id)}</b>
                  <span className="msr-p-role">
                    {isSelf ? 'you · this console' : (m.role ?? m.device_id ?? 'device')}
                    {m.ids.some((id) => grantSources[id] === 'synthetic') && (
                      <span className="msr-synth-tag" title="Synthetic audio, not a voice">
                        SYNTH
                      </span>
                    )}
                  </span>
                </span>
                <StatusGlyph tone={isHeld ? 'ok' : 'off'} shape={isHeld ? 'dot' : 'ring'} label={isHeld ? 'speaking' : 'idle'} />
                {!isSelf && (
                  <input
                    type="range"
                    className="msr-p-vol"
                    min={0}
                    max={100}
                    value={Math.round(vol * 100)}
                    aria-label={`Volume ${m.username ?? m.peer_id}`}
                    title="Your listen volume for this participant (local only, not sent to others)"
                    onChange={(e) => m.ids.forEach((id) => setPeerVolume(id, Number(e.target.value) / 100))}
                  />
                )}
                <span className="msr-p-actions">
                  <button
                    type="button"
                    className={`msr-p-btn${isMuted ? ' is-off' : ''}`}
                    aria-pressed={isMuted}
                    aria-label={`Mute ${m.username ?? m.peer_id}`}
                    title={isMuted ? `Unmute ${m.username ?? m.peer_id}` : `Mute ${m.username ?? m.peer_id}`}
                    disabled={!dispatchScope || isSelf}
                    onClick={() =>
                      // Mute is per connection on the wire; a person owns several.
                      m.ids.forEach((id) =>
                        micRef.current?.sendFloorCommand({
                          type: 'floor_mute_set',
                          target_peer_id: id,
                          muted: !isMuted,
                        }),
                      )
                    }
                  >
                    <svg className="msr-ic" viewBox="0 0 24 24" aria-hidden="true">
                      <rect x="9" y="3" width="6" height="11" rx="3" />
                      <path d="M5 11a7 7 0 0 0 14 0M12 18v3M4 4l16 16" />
                    </svg>
                  </button>
                  {!isSelf && (
                    <>
                      <button type="button" className="msr-p-btn" disabled aria-label={`Whisper to ${m.username ?? m.peer_id}`} title="Not available: no whisper channel on the server">
                        <svg className="msr-ic" viewBox="0 0 24 24" aria-hidden="true"><path d="M4 9v6h4l5 4V5L8 9H4" /></svg>
                      </button>
                      <button type="button" className="msr-p-btn" disabled aria-label={`Call ${m.username ?? m.peer_id}`} title="Not available: no 1:1 call signalling on the server">
                        <svg className="msr-ic" viewBox="0 0 24 24" aria-hidden="true"><path d="M5 4h4l2 5-2.5 1.5a11 11 0 0 0 5 5L15 13l5 2v4a2 2 0 0 1-2 2A16 16 0 0 1 3 6a2 2 0 0 1 2-2" /></svg>
                      </button>
                    </>
                  )}
                </span>
              </div>
            );
          })}
          {!rows.length && (
            <div className="msr-part-empty">roster arrives with the join snapshot…</div>
          )}
        </div>

        <div className="msr-chan-side">
          <div className="msr-chan-tabs" role="tablist">
            {([['floor', 'Floor'], ['rec', 'Recordings'], ['comms', 'Comms'], ['diag', 'Diagnostics']] as const).map(([id, label]) => (
              <button
                key={id}
                role="tab"
                type="button"
                id={`msr-tab-${id}`}
                aria-selected={tab === id}
                aria-controls="msr-chan-panel"
                tabIndex={tab === id ? 0 : -1}
                className={`msr-chan-tab${tab === id ? ' is-on' : ''}`}
                onClick={() => setTab(id)}
                onKeyDown={(e) => {
                  const order = ['floor', 'rec', 'comms', 'diag'] as const;
                  const at = order.indexOf(tab);
                  if (e.key === 'ArrowRight') { e.preventDefault(); setTab(order[(at + 1) % 4]); }
                  if (e.key === 'ArrowLeft') { e.preventDefault(); setTab(order[(at + 3) % 4]); }
                }}
              >
                {label}
              </button>
            ))}
          </div>

          <div className="msr-chan-panel" id="msr-chan-panel" role="tabpanel" aria-labelledby={`msr-tab-${tab}`}>
            {tab === 'floor' && (
              <div className="msr-chan-card">
                <div className="msr-card-title">Floor</div>
                <div className="msr-chan-q">
                  Holder: <b>{youHold ? 'you' : otherHolder ? peerLabel(otherHolder) : '—'}</b> · Queue: <b>{queueLen}</b>
                  <div className="msr-chan-q-order">{queueLen ? `${queueLen} waiting` : 'queue empty'}</div>
                </div>
                <div className="msr-chan-actions">
                  <button type="button" className="msr-btn" disabled={!live || youHold} onClick={press} title={youHold ? 'you already hold the floor' : undefined}>
                    Request floor
                  </button>
                  <button type="button" className="msr-btn" disabled={!youHold} onClick={releasePress} title={youHold ? undefined : 'no one holds the floor'}>
                    Release floor
                  </button>
                  <button
                    type="button"
                    className="msr-btn"
                    aria-pressed={mutedPeers.includes(selfPeer ?? '')}
                    disabled={!selfPeer}
                    title="Stops your own listening for this channel (local)"
                    onClick={() => {
                      soundOnRef.current = !soundOnRef.current;
                      setSoundOn(soundOnRef.current);
                      localStorage.setItem('mediaservo_cues_muted', soundOnRef.current ? '0' : '1');
                      for (const [, el] of audioEls.current) el.muted = !soundOnRef.current;
                    }}
                  >
                    {soundOn ? 'Mute channel (listen off)' : 'Unmute channel'}
                  </button>
                  <button
                    type="button"
                    className={`msr-btn msr-btn-danger${armed ? ' is-armed' : ''}`}
                    aria-pressed={armed}
                    disabled={!dispatchScope || !live || youHold}
                    title={
                      dispatchScope
                        ? 'Emergency insert: preempt the current holder (two clicks)'
                        : 'Not available: needs the dispatcher role'
                    }
                    onClick={emergencyClick}
                  >
                    {armed ? 'Confirm insert?' : 'Emergency insert'}
                  </button>
                  <label className="msr-vol-row">
                    <span>Listen volume</span>
                    <input
                      type="range"
                      className="msr-vol"
                      min={0}
                      max={100}
                      value={Math.round(volume * 100)}
                      aria-label="Listen volume"
                      onChange={(e) => {
                        const v = Number(e.target.value) / 100;
                        volumeRef.current = v;
                        setVolume(v);
                        for (const [, el] of audioEls.current) el.volume = v;
                      }}
                    />
                  </label>
                </div>
                {emergMsg && <p className="msr-chan-note" role="status">{emergMsg}</p>}
                {!dispatchScope && (
                  <p className="msr-chan-note">Floor controls beyond request/release need the dispatcher role.</p>
                )}
              </div>
            )}

            {tab !== 'floor' && (
              <div className="msr-chan-card">
                <div className="msr-card-title">
                  {{ rec: 'Recordings', comms: 'Comms', diag: 'Diagnostics' }[tab as 'rec' | 'comms' | 'diag']}
                </div>
                <div className="msr-chan-empty">
                  {tab === 'rec' && 'Not connected: the server has no recording store. The 15s replay buffer is local only.'}
                  {tab === 'comms' && 'Not connected: no comms backend yet.'}
                  {tab === 'diag' && 'Not connected: no per-session diagnostics yet.'}
                </div>
                {tab === 'rec' && (
                  <div className="msr-chan-actions">
                    <button
                      type="button"
                      className="msr-btn"
                      aria-pressed={replayEnabled}
                      disabled={!mixRef.current}
                      title={mixRef.current ? 'Local rolling buffer (wiped when you leave)' : 'no audio source yet'}
                      onClick={() => {
                        const replay = replayRef.current;
                        if (!replay) return;
                        const next = !replayEnabled;
                        setReplayEnabled(next);
                        replay.setEnabled(next);
                        if (next && mixRef.current) {
                          try {
                            replay.attach(mixRef.current.stream);
                          } catch {
                            /* MediaRecorder unavailable */
                          }
                        }
                      }}
                    >
                      replay buffer {replayEnabled ? 'on' : 'off'}
                    </button>
                    <button type="button" className="msr-btn" disabled={!replayRecording} onClick={replayNow} title={replayRecording ? 'Play the last 15s captured locally' : 'nothing buffered yet'}>
                      replay 15s
                    </button>
                    {onRetain && (
                      <button type="button" className="msr-btn" disabled={!replayRecording} onClick={() => { setRetainMsg(null); setRetainOpen(true); }}>
                        retain 15s
                      </button>
                    )}
                  </div>
                )}
                {tab === 'rec' && retainMsg && <p className="msr-chan-note" role="status">{retainMsg}</p>}
                {tab === 'diag' && (
                  <div className="msr-chan-actions">
                    <button
                      type="button"
                      className="msr-btn"
                      aria-pressed={soundOn}
                      onClick={() => {
                        soundOnRef.current = !soundOnRef.current;
                        setSoundOn(soundOnRef.current);
                        localStorage.setItem('mediaservo_cues_muted', soundOnRef.current ? '0' : '1');
                      }}
                    >
                      Cues {soundOn ? 'on' : 'off'}
                    </button>
                    <button
                      type="button"
                      className="msr-btn"
                      aria-pressed={scanOn}
                      disabled={(scanRooms ?? []).length <= 1}
                      title={(scanRooms ?? []).length <= 1 ? 'no other talk rooms to scan' : 'listen across monitored groups'}
                      onClick={() => setScanOn((v) => !v)}
                    >
                      scan {scanOn ? 'on' : 'off'} ({Math.min((scanRooms ?? []).length, MON_CAP)}/{MON_CAP})
                    </button>
                  </div>
                )}
              </div>
            )}
          </div>
        </div>
      </div>

      {retainOpen && (
        <Confirm
          open
          title="Retain the last 15 s?"
          message="Saves the recent audio to the server with 7-day retention. Every retain / download / withdraw is audited. Nothing is uploaded without this explicit consent."
          confirmLabel="Retain"
          onConfirm={() => {
            setRetainOpen(false);
            const clip = replayRef.current?.exportClip(15_000);
            if (!clip || !onRetain) {
              setRetainMsg('nothing buffered yet');
              return;
            }
            onRetain(clip)
              .then(() => setRetainMsg('retained — see Evidence (7-day retention, audited)'))
              .catch((e: unknown) =>
                setRetainMsg(`retain failed: ${e instanceof Error ? e.message : String(e)}`),
              );
          }}
          onCancel={() => setRetainOpen(false)}
        />
      )}
    </div>
  );
}
