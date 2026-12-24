import { mount } from 'svelte'
import './theme/theme.css'
import { themeFromQuery } from './theme/query'
import { initTheme } from './theme/theme'
import App from './App.svelte'

// Тема приходит в адресе и применяется до монтирования: первый кадр сразу в нужных цветах.
initTheme(themeFromQuery(location.search))

const target = document.getElementById('app')
if (!target) throw new Error('#app not found')

// Превью только в режиме разработки: npm run dev → /#theme, /#tabs, /#ai, /#settings, /#data, /#private. В сборку не попадают.
const route = location.hash.split('?')[0]
if (import.meta.env.DEV && route === '#theme') {
  void import('./theme/preview/ThemePreview.svelte').then(({ default: ThemePreview }) =>
    mount(ThemePreview, { target }),
  )
} else if (import.meta.env.DEV && route === '#tabs') {
  void import('./chrome/preview/TabsPreview.svelte').then(({ default: TabsPreview }) =>
    mount(TabsPreview, { target }),
  )
} else if (import.meta.env.DEV && route === '#ai') {
  void import('./ai-panel/preview/AiPreview.svelte').then(({ default: AiPreview }) => mount(AiPreview, { target }))
} else if (import.meta.env.DEV && route === '#settings') {
  void import('./settings/preview/SettingsPreview.svelte').then(({ default: SettingsPreview }) =>
    mount(SettingsPreview, { target }),
  )
} else if (import.meta.env.DEV && route === '#data') {
  void import('./library/preview/DataPreview.svelte').then(({ default: DataPreview }) => mount(DataPreview, { target }))
} else if (import.meta.env.DEV && route === '#private') {
  void import('./private/preview/PrivatePreview.svelte').then(({ default: PrivatePreview }) =>
    mount(PrivatePreview, { target }),
  )
} else {
  mount(App, { target })
}
