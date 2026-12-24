import { svelte } from '@sveltejs/vite-plugin-svelte'
import { resolve } from 'node:path'
import { defineConfig, type Plugin } from 'vite'

/**
 * Первый кадр — только после скрипта страницы: тему ставит он, а до него был бы виден
 * запасной тёмный фон из theme.css, в светлой теме — вспышка.
 */
const renderBlocking: Plugin = {
  name: 'encrypt-render-blocking',
  apply: 'build',
  transformIndexHtml: {
    order: 'post',
    handler: (html) => html.replace('<script type="module"', '<script type="module" blocking="render"'),
  },
}

// https://vite.dev/config/
export default defineConfig({
  plugins: [svelte(), renderBlocking],
  build: {
    rolldownOptions: {
      // Интерфейс браузера (encrypt://ui/), новая вкладка (encrypt://newtab/), настройки
      // (encrypt://settings/) и история (encrypt://history/). Результат: dist/<страница>.html,
      // общие ресурсы в dist/assets/.
      input: {
        index: resolve(import.meta.dirname, 'index.html'),
        newtab: resolve(import.meta.dirname, 'newtab.html'),
        settings: resolve(import.meta.dirname, 'settings.html'),
        library: resolve(import.meta.dirname, 'library.html'),
      },
    },
  },
})
