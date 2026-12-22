import { defineConfig } from 'vite';

export default defineConfig({
  clearScreen: false,
  server: { watch: { ignored: ['**/src-tauri/**', '**/target/**'] } },
  build: { target: 'chrome130', rollupOptions: { input: ['bubble.html', 'settings.html'] } },
});
