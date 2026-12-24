import { defineConfig, type Plugin } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';

/** Passages propres à la version web dans les composants communs, entre `web:debut` et `web:fin` (commentaire
 *  HTML ou `//`) : retirés avant la compilation des autres paquets. Le paquet Windows n'en garde ni code,
 *  ni style, ni nœud vide (un `{#if}` toujours faux en laisserait un). */
const sansPassagesWeb = (): Plugin => ({
  name: 'comicrust-sans-passages-web',
  enforce: 'pre',
  transform(code, id) {
    if (!id.endsWith('.svelte') || !code.includes('web:debut')) return;
    return { code: code.replace(/(?:<!--|\/\/) web:debut[\s\S]*?web:fin(?: -->)?/g, ''), map: null };
  },
});

// Tauri sert `frontend/dist` (build) ou http://localhost:5173 (dev, voir tauri.conf.json).
// `vite build --mode web` : interface de la version Docker, dans `dist-web` (docs/docker/API.md).
export default defineConfig(({ mode }) => ({
  plugins: [...(mode === 'web' ? [] : [sansPassagesWeb()]), svelte()],
  clearScreen: false,
  // fs.allow : le mode simulé lit les thèmes livrés (crates/comicrust-tauri/themes) hors de frontend/.
  server: {
    port: 5173,
    strictPort: true,
    fs: { allow: ['..'] },
    // `npm run dev -- --mode web` : l'API est servie par un comicrust-web local.
    proxy: mode === 'web' ? { '/api': 'http://127.0.0.1:8080' } : undefined,
  },
  // WebView2 (Chromium récent) : pas besoin de cibler d'anciens navigateurs.
  build: { target: 'es2022', outDir: mode === 'web' ? 'dist-web' : 'dist', emptyOutDir: true },
}));
