/**
 * Pure metric math shared by the browser player.
 *
 * These helpers exist so the formulas can be unit-tested without a live
 * RTCPeerConnection; the caller owns the cumulative baselines and the
 * liveness/watchdog state.
 */

/** Network RTT in ms from a candidate-pair report.
 *  `currentRoundTripTime` is 0 on an ICE-lite passive end (the repo's native
 *  side hit the same thing), so fall back to totalRoundTripTime /
 *  responsesReceived. Sub-millisecond values round up to 1 rather than 0. */
export function rttMs(pair: {
  currentRoundTripTime?: number;
  totalRoundTripTime?: number;
  responsesReceived?: number;
}): number {
  const current = pair.currentRoundTripTime;
  if (typeof current === 'number' && current > 0) return Math.ceil(current * 1000);
  const total = pair.totalRoundTripTime;
  const responses = pair.responsesReceived;
  if (typeof total === 'number' && total > 0 && typeof responses === 'number' && responses > 0) {
    return Math.ceil((total / responses) * 1000);
  }
  return 0;
}

/** Average decode time (ms/frame) from cumulative counters.
 *  Undefined until there is a positive frame delta and a baseline (first
 *  sample is "no value", never 0). A counter reset clamps the time delta. */
export function avgDecodeMs(
  prevTimeS: number,
  prevFrames: number,
  timeS: number,
  frames: number,
): number | undefined {
  if (prevTimeS <= 0 || frames <= prevFrames) return undefined;
  const timeDeltaS = Math.max(0, timeS - prevTimeS);
  const framesDelta = frames - prevFrames;
  return Math.round((timeDeltaS * 1000 / framesDelta) * 10) / 10;
}

/** Average jitter-buffer residency (ms per emitted frame) from cumulative
 *  counters — the "playout" segment, which excludes network transit.
 *  Undefined until at least one frame was emitted in the window. */
export function playoutMs(
  prevDelayS: number,
  prevEmitted: number,
  delayS: number,
  emitted: number,
): number | undefined {
  if (prevEmitted <= 0 || emitted <= prevEmitted) return undefined;
  const emittedDelta = emitted - prevEmitted;
  const delayDeltaS = Math.max(0, delayS - prevDelayS);
  return Math.round((delayDeltaS * 1000) / emittedDelta);
}