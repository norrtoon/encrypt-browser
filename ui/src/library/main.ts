/**
 * Вход страницы истории (encrypt://history/), позже — и закладок с загрузками. Отдельная
 * точка сборки: ui/library.html → dist/library.html. Открывается вкладкой, мост свой (bridge.ts).
 */
import { mount } from 'svelte'
import '../theme/theme.css'
import { themeFromQuery } from '../theme/query'
import { initTheme } from '../theme/theme'
import LibraryApp from './LibraryApp.svelte'

initTheme(themeFromQuery(location.search))

const target = document.getElementById('app')
if (!target) throw new Error('#app not found')
mount(LibraryApp, { target })
