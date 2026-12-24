<script lang="ts">
  /*
   * Страница истории, подключённая к ядру. Закладки и загрузки появятся здесь же: раздел виден,
   * когда для него есть данные.
   */
  import { setTheme } from '../theme/theme'
  import { createBridge, type HistoryEvent } from './bridge'
  import LibraryPage from './LibraryPage.svelte'
  import type { HistoryData } from './types'

  /** null — ядро ещё не прислало список. */
  let history = $state.raw<HistoryData | null>(null)
  /** Для «Сегодня» и «Вчера»: вкладка бывает открыта днями. */
  let now = $state(Date.now())

  const bridge = createBridge(
    (command) => window.encryptHistory?.send(JSON.stringify(command)),
    (data) => {
      history = data
      now = Date.now()
    },
  )

  window.__encryptHistory = (event: HistoryEvent) => {
    if (event.type === 'Theme') setTheme(event.theme)
    else bridge.receive(event)
  }
  bridge.load()
</script>

<svelte:document onvisibilitychange={() => (now = Date.now())} />

{#if history}
  <LibraryPage data={{ history }} section="history" {now} actions={{ onsection: () => {}, history: bridge.actions }} />
{/if}
