import { defineConfig } from 'vite';

export default defineConfig({
  root: 'ui-mobile',
  base: './',
  build: {
    outDir: 'dist',
    emptyOutDir: true,
  },
  clearScreen: false,
  server: {
    port: 1421,
    strictPort: true,
  },
});
