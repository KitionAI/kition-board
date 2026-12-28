import { fileURLToPath } from 'node:url'
import react from '@vitejs/plugin-react'
import { defineConfig } from 'vite'

// The kit package is served from wherever a host puts it, so every asset path is relative.
export default defineConfig({
  base: './',
  plugins: [react()],
  resolve: {
    // @kition/base may be linked from a kition-base checkout (KITION_LINK=1, .pnpmfile.cjs); one React for the page.
    dedupe: ['react', 'react-dom'],
  },
  // The kit editor's own CommonJS dependency (React's useSyncExternalStore shim) is pre-bundled, or the
  // development server hands the page a module without its named export.
  optimizeDeps: {
    exclude: ['@kition/base'],
    include: ['@kition/base > use-sync-external-store/shim'],
  },
  worker: { format: 'es' },
  server: {
    port: 5191,
    fs: { allow: [fileURLToPath(new URL('..', import.meta.url)), fileURLToPath(new URL('../../kition-base', import.meta.url)), fileURLToPath(new URL('../../kition-tessera', import.meta.url))] },
  },
  build: {
    outDir: 'dist',
    rollupOptions: { input: { index: fileURLToPath(new URL('index.html', import.meta.url)), dev: fileURLToPath(new URL('dev.html', import.meta.url)) } },
  },
})
