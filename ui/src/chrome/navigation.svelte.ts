/**
 * Состояние навигации вкладки сайта. Обновляется только событиями ядра:
 * никаких таймеров и опроса (SPEC §8, «в покое ~0 CPU»).
 */
import { onEvent, send, type Command } from './ipc'

export const navigation = $state({
  url: '',
  title: '',
  canGoBack: false,
  canGoForward: false,
  loading: false,
})

onEvent((event) => {
  if (event.type !== 'NavigationState') return
  navigation.url = event.url
  navigation.title = event.title
  navigation.canGoBack = event.canGoBack
  navigation.canGoForward = event.canGoForward
  navigation.loading = event.loading
})

export function command(cmd: Command): void {
  send(cmd)
}
