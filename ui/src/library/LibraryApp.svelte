<script lang="ts">
  // Разделы используют один мост библиотеки.
  import { downloadActions, type Download } from '../downloads/types'
  import { setTheme } from '../theme/theme'
  import { createBridge, type HistoryCommand, type HistoryEvent } from './bridge'
  import LibraryPage from './LibraryPage.svelte'
  import type { Bookmark, BookmarkActions, HistoryData } from './types'

  /** null — ядро ещё не прислало список. */
  let history = $state.raw<HistoryData | null>(null)
  /** Для «Сегодня» и «Вчера»: вкладка бывает открыта днями. */
  let now = $state(Date.now())

  const section = location.hostname === 'downloads' ? 'downloads' : location.hostname === 'bookmarks' ? 'bookmarks' : 'history'
  let downloads = $state.raw<Download[]>([])
  let bookmarks = $state.raw<Bookmark[]>([])
  let failed = $state(false)
  const send = (command: HistoryCommand) => window.encryptHistory?.send(JSON.stringify(command))
  const bridge = createBridge(
    send,
    (data) => {
      history = data
      now = Date.now()
    },
  )

  const actions: BookmarkActions = {
    onopen: bridge.actions.onopen,
    onsave: (draft) => send({ type: 'EditBookmark', edit: { kind: 'Save', ...draft } }),
    onremove: (id) => send({ type: 'EditBookmark', edit: { kind: 'Remove', id } }),
    onundo: () => send({ type: 'EditBookmark', edit: { kind: 'Undo' } }),
    onreorder: (id, delta) => send({ type: 'EditBookmark', edit: { kind: 'Reorder', id, delta } }),
  }

  window.__encryptHistory = (event: HistoryEvent) => {
    if (event.type === 'Downloads') downloads = event.items
    else if (event.type === 'Theme') setTheme(event.theme)
    else if (event.type === 'Bookmarks') {
      bookmarks = event.items.map((item) => ({ ...item, favicon: null }))
      failed = false
    } else if (event.type === 'BookmarkFailed' || event.type === 'FolderFailed') failed = true
    else bridge.receive(event)
  }
  if (section === 'history') bridge.load()
  else {
    document.title = section === 'bookmarks' ? 'Закладки' : 'Загрузки'
    history = { entries: [], more: false, failed: false }
    if (section === 'bookmarks') send({ type: 'ListBookmarks' })
  }
</script>

<svelte:document onvisibilitychange={() => (now = Date.now())} />

{#if history}
  {#if failed}
    <div class="failure" role="alert">
      {section === 'downloads' ? 'Не удалось открыть папку «Загрузки».' : 'Не удалось сохранить изменения. Проверьте адрес и папку.'}
      <button onclick={() => (failed = false)}>Закрыть</button>
    </div>
  {/if}
  <LibraryPage data={{ history, bookmarks, downloads }} {section} {now}
    onfolder={() => {
      failed = false
      send({ type: 'OpenDownloadsFolder' })
    }}
    actions={{
      onsection: (id) => { if (id !== section) send({ type: 'Library', section: id }) },
      history: bridge.actions,
      bookmarks: actions,
      downloads: downloadActions(send),
    }} />
{/if}

<style>
  .failure {
    position: fixed;
    z-index: 10;
    bottom: var(--space-4);
    left: 50%;
    transform: translateX(-50%);
    padding: var(--space-3);
    border-radius: var(--radius);
    background: var(--surface-overlay);
    color: var(--text);
    box-shadow: var(--shadow-lg);
  }
  button {
    color: var(--accent);
    background: none;
    border: 0;
  }
</style>
