import { mount } from 'svelte'
import './theme/theme.css'
import { initTheme } from './theme/theme'
import App from './App.svelte'

// Тема применяется до монтирования, чтобы первый кадр был в нужных цветах.
initTheme()

const target = document.getElementById('app')
if (!target) throw new Error('#app not found')

// Превью только в режиме разработки: npm run dev → /#theme, /#tabs, /#ai. В сборку не попадают.
const route = location.hash.split('?')[0]
if (import.meta.env.DEV && route === '#theme') {
  void import('./theme/preview/ThemePreview.svelte').then(({ default: ThemePreview }) =>
    mount(ThemePreview, { target }),
  )
} else if (import.meta.env.DEV && route === '#tabs') {
  void import('./chrome/mockup/preview/TabsPreview.svelte').then(({ default: TabsPreview }) =>
    mount(TabsPreview, { target }),
  )
} else if (import.meta.env.DEV && route === '#ai') {
  void import('./ai-panel/preview/AiPreview.svelte').then(({ default: AiPreview }) => mount(AiPreview, { target }))
} else {
  mount(App, { target })
}
