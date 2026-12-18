import { svelte } from '@sveltejs/vite-plugin-svelte'
import { resolve } from 'node:path'
import { defineConfig } from 'vite'

// https://vite.dev/config/
export default defineConfig({
  plugins: [svelte()],
  build: {
    rolldownOptions: {
      // Две страницы: интерфейс браузера (encrypt://ui/) и новая вкладка (encrypt://newtab/).
      // Результат: dist/index.html, dist/newtab.html, общие ресурсы в dist/assets/.
      input: {
        index: resolve(import.meta.dirname, 'index.html'),
        newtab: resolve(import.meta.dirname, 'newtab.html'),
      },
    },
  },
})
