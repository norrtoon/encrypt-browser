/**
 * Вход страницы новой вкладки (encrypt://newtab/). Отдельная точка сборки:
 * ui/newtab.html → dist/newtab.html. Моста к ядру у страницы нет.
 */
import { mount } from 'svelte'
import '../theme/theme.css'
import { initTheme } from '../theme/theme'
import NewTab from './NewTab.svelte'
import { themeFromQuery } from './settings'

// Тема — из параметров адреса (их может передать ядро), иначе по умолчанию.
initTheme(themeFromQuery(location.search))

const target = document.getElementById('app')
if (!target) throw new Error('#app not found')
mount(NewTab, { target })
