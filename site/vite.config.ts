import { defineConfig } from 'vite';

/** The website. It has nothing to do with the app's build, which stays in ../vite.config.ts. */
export default defineConfig({
  root: import.meta.dirname,
  base: './', // works in any folder, such as /WordTaxi/
  clearScreen: false,
  server: { host: 'localhost', port: 4173, strictPort: true, fs: { allow: ['..'] } },
  build: { target: ['chrome123', 'edge123', 'firefox121', 'safari17.5'], outDir: 'dist', emptyOutDir: true },
});
