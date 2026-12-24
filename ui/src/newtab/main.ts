/**
 * Вход страницы новой вкладки (encrypt://newtab/). Отдельная точка сборки:
 * ui/newtab.html → dist/newtab.html. Моста к ядру у страницы нет.
 */
import { mount } from 'svelte'
import '../theme/theme.css'
import { themeFromQuery } from '../theme/query'
import { initTheme } from '../theme/theme'
import NewTab from './NewTab.svelte'
import PrivateNewTab from './PrivateNewTab.svelte'

// Тема — из параметров адреса, которые передаёт ядро.
const { privateWindow } = initTheme(themeFromQuery(location.search))

const target = document.getElementById('app')
if (!target) throw new Error('#app not found')
mount(privateWindow ? PrivateNewTab : NewTab, { target })
