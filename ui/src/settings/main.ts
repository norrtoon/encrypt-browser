/**
 * Вход страницы настроек (encrypt://settings/). Отдельная точка сборки:
 * ui/settings.html → dist/settings.html. Открывается вкладкой, мост у неё свой (bridge.ts).
 */
import { mount } from 'svelte'
import '../theme/theme.css'
import { themeFromQuery } from '../theme/query'
import { initTheme } from '../theme/theme'
import SettingsApp from './SettingsApp.svelte'

initTheme(themeFromQuery(location.search))

const target = document.getElementById('app')
if (!target) throw new Error('#app not found')
const section = new URLSearchParams(location.search).get('section')
mount(SettingsApp, { target, props: { section: section === 'newtab' || section === 'sites' ? section : undefined } })
