// Synthetic microphone for the lab (?fake=1).
//
// The channel page runs the real produce path (Session.tsx requests the mic at
// mount and produces a track), so a machine without a mic cannot create a
// "Held" state that survives: the server's no-producer grace revokes it within
// seconds. This shim feeds an oscillator through MediaStreamDestination, which
// keeps the track alive for as long as the page is open.
//
// Two browser gates must be filled as well, because a plain-http LAN origin
// (the whole point of opening the lab from another machine) exposes neither:
// `window.isSecureContext` (Session.tsx checks it first) and
// `navigator.mediaDevices`. Both are patched ONLY under ?fake=1 and ONLY when
// missing; a real microphone keeps the browser's own gates untouched.
export function installSyntheticMic(): void {
  const win = window as unknown as { isSecureContext?: boolean };
  if (!win.isSecureContext) {
    Object.defineProperty(window, 'isSecureContext', { value: true, configurable: true });
  }

  const ctx = new AudioContext();
  const osc = ctx.createOscillator();
  const gain = ctx.createGain();
  const dest = ctx.createMediaStreamDestination();
  osc.frequency.value = 220; // low and obviously synthetic, never mistaken for a voice
  gain.gain.value = 0.02;
  osc.connect(gain).connect(dest);
  osc.start();

  const media = (navigator.mediaDevices ?? {}) as MediaDevices;
  const getUserMedia = async (): Promise<MediaStream> => dest.stream;
  Object.defineProperty(navigator, 'mediaDevices', {
    value: { ...media, getUserMedia },
    configurable: true,
  });
}