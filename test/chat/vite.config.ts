import { defineConfig } from 'vite';

// A stand-in for Discord: the same accessibility layout and the same kind of text box (Slate).
// Built as one plain script, so a browser can open it from disk.
export default defineConfig({
  define: { 'process.env.NODE_ENV': '"production"' },
  build: {
    target: 'chrome130',
    outDir: 'src-tauri/target/chat',
    emptyOutDir: true,
    lib: { entry: 'test/chat/chat.tsx', formats: ['iife'], name: 'chat', fileName: () => 'chat.js' },
  },
});
