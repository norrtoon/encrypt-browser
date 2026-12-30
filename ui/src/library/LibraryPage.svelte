<script lang="ts">
  /*
   * История, закладки и загрузки: одна страница-вкладка в стиле настроек. Разделы слева (в узком
   * окне сверху), поиск ищет в открытом разделе.
   */
  import '../settings/settings.css'
  import './library.css'
  import Icon from '../chrome/Icon.svelte'
  import type { IconName } from '../chrome/icons'
  import BookmarksView from './BookmarksView.svelte'
  import DownloadsView from './DownloadsView.svelte'
  import HistoryView from './HistoryView.svelte'
  import type { LibraryActions, LibraryData, LibrarySection } from './types'

  let {
    data,
    section,
    now = Date.now(),
    clock = Date.now,
    onfolder,
    actions,
  }: {
    data: LibraryData
    section: LibrarySection
    /** Для «Сегодня» и «Вчера». */
    now?: number
    /** Точное время: промежуток для очистки считается от него. */
    clock?: () => number
    onfolder?: () => void
    actions: LibraryActions
  } = $props()

  const SECTIONS: { id: LibrarySection; name: string; icon: IconName; find: string }[] = [
    { id: 'history', name: 'История', icon: 'history', find: 'Найти в истории' },
    { id: 'bookmarks', name: 'Закладки', icon: 'star', find: 'Найти в закладках' },
    { id: 'downloads', name: 'Загрузки', icon: 'download', find: 'Найти в загрузках' },
  ]
  const sections = $derived(SECTIONS.filter((s) => data[s.id]))
  const current = $derived(SECTIONS.find((s) => s.id === section) ?? SECTIONS[0])

  let query = $state('')

  function search(text: string) {
    query = text
    if (section === 'history') actions.history.onsearch(text.trim())
  }

  function show(id: LibrarySection) {
    if (query) search('')
    actions.onsection(id)
  }
</script>

<div class="library settings">
  <div class="layout">
    <nav aria-label="Разделы">
        <input
          type="search"
          placeholder={current.find}
          aria-label={current.find}
          value={query}
          oninput={(e) => search(e.currentTarget.value)}
          onkeydown={(e) => {
            if (e.key === 'Escape' && query) {
              e.preventDefault()
              search('')
            }
          }}
        />
      {#if sections.length > 1}
        <ul>
          {#each sections as s (s.id)}
            <li>
              <button type="button" aria-current={s.id === section ? 'page' : undefined} onclick={() => show(s.id)}
                ><Icon name={s.icon} />{s.name}</button
              >
            </li>
          {/each}
        </ul>
      {/if}
    </nav>

    <main>
      <div class="content">
        {#if section === 'history'}
          {#key query}
            <HistoryView data={data.history} searching={query.trim() !== ''} {now} {clock} actions={actions.history} />
          {/key}
        {:else if section === 'bookmarks' && data.bookmarks && actions.bookmarks}
          <BookmarksView list={data.bookmarks} {query} actions={actions.bookmarks} />
        {:else if section === 'downloads' && data.downloads && actions.downloads}
          <DownloadsView list={data.downloads} {query} {onfolder} actions={actions.downloads} />
        {/if}
      </div>
    </main>
  </div>
</div>

<style>
  .library {
    container: library / inline-size;
    height: 100%;
    background: var(--bg);
    color: var(--text);
    cursor: default;
  }

  .layout {
    display: grid;
    grid-template-rows: minmax(0, 1fr);
    grid-template-columns: 240px minmax(0, 1fr);
    height: 100%;
  }

  nav {
    padding: var(--space-8) var(--space-4) var(--space-4) var(--space-5);
    overflow-y: auto;
  }

  ul {
    display: grid;
    gap: 2px;
    margin: var(--space-4) 0 0;
    padding: 0;
    list-style: none;
  }

  li button {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    width: 100%;
    min-height: 32px;
    padding: 0 var(--space-3);
    border: 0;
    border-radius: var(--radius);
    background: transparent;
    color: var(--text-secondary);
    font: inherit;
    white-space: nowrap;
  }

  li button:hover {
    background: var(--fill-hover);
    color: var(--text);
  }

  li button[aria-current] {
    background: var(--accent-soft);
    color: var(--accent-text);
    font-weight: var(--weight-medium);
  }

  main {
    min-width: 0;
    padding: var(--space-8) var(--space-8) 0;
  }

  .content {
    position: relative;
    display: flex;
    flex-direction: column;
    max-width: 800px;
    height: 100%;
  }

  @container library (max-width: 680px) {
    .layout {
      grid-template-rows: auto minmax(0, 1fr);
      grid-template-columns: minmax(0, 1fr);
    }

    nav {
      padding: var(--space-4) var(--space-4) var(--space-2);
      border-bottom: 1px solid var(--border);
      overflow: visible;
    }

    ul {
      display: flex;
      flex-wrap: wrap;
      margin-top: var(--space-2);
    }

    li button {
      padding: 0 var(--space-2);
    }

    main {
      padding: var(--space-4) var(--space-4) 0;
    }
  }
</style>
