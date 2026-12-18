import { mount } from 'svelte'
import './theme/theme.css'
import { initTheme } from './theme/theme'
import App from './App.svelte'

// Тема применяется до монтирования, чтобы первый кадр был в нужных цветах.
initTheme()

const target = document.getElementById('app')
if (!target) throw new Error('#app not found')

// Превью тем только в режиме разработки: npm run dev → /#theme. В сборку не попадает.
if (import.meta.env.DEV && location.hash === '#theme') {
  void import('./theme/preview/ThemePreview.svelte').then(({ default: ThemePreview }) =>
    mount(ThemePreview, { target }),
  )
} else {
  mount(App, { target })
}
