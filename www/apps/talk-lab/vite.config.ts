import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';

// Talk lab (intercom-board V59): the cross-host intercom client used to drive
// real Held/Queued states. Same posture as apps/monitor — relative base so the
// dist works under the caddy /talk-lab subpath, and the dev/preview proxy
// forwards /api + /ws to the server so the page is same-origin in every mode.
const proxy = {
  '/api': { target: 'http://127.0.0.1:9800', changeOrigin: true, ws: true },
  '/ws': { target: 'ws://127.0.0.1:9800', ws: true, changeOrigin: true },
};

export default defineConfig({
  base: './',
  plugins: [react()],
  server: { host: '0.0.0.0', port: 5177, proxy },
  preview: { port: 5177, proxy },
  build: { outDir: 'dist', sourcemap: true },
});