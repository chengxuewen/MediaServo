/**
 * Unified-trailer playback latency (S5, ruling 24B).
 *
 * The receiver reads the LKTS packet trailer (capture wall-clock us) keyed by RTP
 * timestamp, and MediaStreamTrackProcessor decoded-frame delivery times keyed by
 * VideoFrame.timestamp (us). The two keys differ in unit/epoch, so we anchor them:
 *   ts_us = (1000/90) * rtp + b   (a stream property, independent of delivery delay)
 * Find the frame-index alignment k minimizing variance of (ts - a*rtp), then pair
 * each decoded delivery with the SAME frame's trailer capture. Nearest-time pairing
 * would re-match a delayed delivery to a different capture frame and cancel an
 * injected delay (S3 falsification), so the rtp anchor is mandatory.
 *
 * LAT = decoded delivery - capture (ruling 11/21: capture -> decoded delivery,
 * before draw). Pure functions here are unit-tested; the live MSTP/transform wiring
 * lives in sfu-client.
 */

const TICKS_TO_US = 1000 / 90; // 90kHz RTP clock -> microseconds

export interface Anchor {
  k: number; // frame-index alignment (probe frame i+k matches MSTP frame i)
  b: number; // ts_us = TICKS_TO_US * rtp + b
  variance: number; // residual variance of (ts - a*rtp) at the best alignment
}

function median(xs: number[]): number {
  if (xs.length === 0) return 0;
  const s = [...xs].sort((a, b) => a - b);
  return s[Math.floor(s.length / 2)];
}

/**
 * Find the anchor between probe RTP timestamps and MSTP frame timestamps.
 * Returns null when there are too few samples to align.
 */
export function findAnchor(rtps: number[], tss: number[]): Anchor | null {
  if (tss.length === 0 || rtps.length < tss.length) return null;
  let best: Anchor | null = null;
  for (let k = 0; k <= rtps.length - tss.length; k++) {
    const bs = tss.map((ts, i) => ts - TICKS_TO_US * rtps[i + k]);
    const mb = median(bs);
    const variance = bs.reduce((s, x) => s + (x - mb) ** 2, 0) / bs.length;
    if (!best || variance < best.variance) best = { k, b: mb, variance };
  }
  return best;
}

/**
 * Per-frame LAT samples (ms): decoded delivery (performance.now domain) minus the
 * anchored trailer capture (sender wall-clock us mapped into the receiver domain).
 * `captureUs` are aligned to `deliveries` via anchor.k (captureUs[i+k] <-> deliveries[i]).
 * Negative samples (clock skew) are dropped, never presented as 0 (ruling 20).
 */
export function latencySamples(
  deliveries: number[],
  captureUs: bigint[],
  timeOrigin: number,
  anchor: Anchor,
): number[] {
  const out: number[] = [];
  for (let i = 0; i < deliveries.length; i++) {
    const cu = captureUs[i + anchor.k];
    if (cu == null) continue;
    const captureMs = Number(cu / 1000n) - timeOrigin;
    const lat = deliveries[i] - captureMs;
    if (lat >= 0 && lat <= 10000) out.push(lat);
  }
  return out;
}

export interface LatencySummary {
  p50: number | null;
  n: number;
}

export function summarize(samples: number[]): LatencySummary {
  if (samples.length === 0) return { p50: null, n: 0 };
  const s = [...samples].sort((a, b) => a - b);
  return { p50: Math.round(s[Math.floor(s.length / 2)] * 10) / 10, n: s.length };
}