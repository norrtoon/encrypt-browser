/**
 * Вкладки окна. Источник правды — ядро (`encrypt_core::tabs`): интерфейс только
 * показывает присланный список и шлёт команды. Обновляется событиями ядра, без таймеров.
 */
import { onEvent, send, type TabInfo } from './ipc'

export const tabs = $state({
  list: [] as TabInfo[],
  active: null as number | null,
})

onEvent((event) => {
  if (event.type === 'TabsChanged') {
    tabs.list = event.tabs
    tabs.active = event.active
  } else if (event.type === 'TabUpdated') {
    const index = tabs.list.findIndex((tab) => tab.id === event.tab.id)
    if (index >= 0) tabs.list[index] = event.tab
  }
})

/** Подпись вкладки: заголовок, иначе адрес, иначе «Новая вкладка». */
export function tabLabel(tab: TabInfo): string {
  return tab.title || tab.url || 'Новая вкладка'
}

export const newTab = () => send({ type: 'NewTab' })
export const closeTab = (id: number) => send({ type: 'CloseTab', id })
export const activateTab = (id: number) => send({ type: 'ActivateTab', id })
