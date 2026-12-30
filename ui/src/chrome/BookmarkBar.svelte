<script lang="ts">
  import type { Bookmark } from '../library/types'
  import type { Tree } from '../library/tree'
  import type { TabData } from './types'
  import { displayTitle } from './url'
  import Favicon from './Favicon.svelte'
  import Icon from './Icon.svelte'
  import IconButton from './IconButton.svelte'

  let { items, tree, tabs, open, menu, prepare }: {
    tree: Tree
    prepare?: () => void
    menu: (item: Bookmark, anchor: DOMRect, enter: () => void) => void
    items: Bookmark[]
    tabs: TabData[]
    open: (url: string, newTab?: boolean) => void
  } = $props()

  const sites = $derived(new Map(tabs.map((tab) => [tab.url, tab])))
  let current = $state<string | null>(null)
  const folder = $derived(items.find((b) => b.id === current && b.url === null))
  const entries = $derived(tree.get(folder?.id ?? null) ?? [])
  let viewport: HTMLDivElement
  let width = $state(0)
  let content = $state(0)
  let left = $state(0)

  function enter(id: string | null) {
    current = id
    viewport.scrollLeft = 0
  }

  function activate(item: Bookmark, event: MouseEvent) {
    if (item.url === null) enter(item.id)
    else open(item.url, event.metaKey || event.button === 1)
  }
</script>

<nav class="bookmarks" aria-label="Панель закладок">
  <button class="all" title="Все закладки (⌘⇧O)" onclick={() => open('encrypt://bookmarks')}>
    <Icon name="star" filled />Все закладки
  </button>
  <span class="divider"></span>
  {#if folder}
    <button class="parent" title="На уровень выше" onclick={() => enter(folder?.parent ?? null)}>
      <Icon name="back" /><span>{folder.title}</span>
    </button>
  {/if}
  <div class="viewport" bind:this={viewport} bind:clientWidth={width} onscroll={() => (left = viewport.scrollLeft)}>
    <div class="items" bind:clientWidth={content}>
      {#each entries as item (item.id)}
        {@const label = displayTitle(item.title, item.url ?? '')}
        {@const tab = item.url ? sites.get(item.url) : null}
        <button
          title={item.url ? `${label}\n${item.url}` : label}
          aria-haspopup="menu"
          onpointerenter={prepare}
          oncontextmenu={(event) => {
            event.preventDefault()
            menu(item, event.currentTarget.getBoundingClientRect(), () => enter(item.id))
          }}
          onkeydown={(event) => {
            if (event.key === 'ContextMenu' || (event.shiftKey && event.key === 'F10')) {
              event.preventDefault()
              menu(item, event.currentTarget.getBoundingClientRect(), () => enter(item.id))
            }
          }}
          onclick={(event) => activate(item, event)}
          onauxclick={(event) => { if (event.button === 1 && item.url) activate(item, event) }}
        >
          {#if item.url}
            <Favicon url={item.url} icon={tab?.favicon} color={tab?.siteColor ?? null} />
          {:else}
            <Icon name="folder" />
          {/if}
          <span dir="auto">{label}</span>
        </button>
      {:else}
        <span class="hint">{folder ? 'В папке пока пусто' : 'Нажмите ⌘D, чтобы добавить страницу'}</span>
      {/each}
    </div>
  </div>
  {#if content > width}
    <IconButton icon="back" size={24} label="Прокрутить закладки влево" disabled={left <= 0}
      onclick={() => viewport.scrollBy(-width, 0)} />
    <IconButton icon="forward" size={24} label="Прокрутить закладки вправо" disabled={left + width >= content - 1}
      onclick={() => viewport.scrollBy(width, 0)} />
  {/if}
</nav>

<style>
  nav, .items, button {
    display: flex;
    align-items: center;
  }
  nav {
    height: 32px;
    padding: 0 var(--space-2) var(--space-1);
    gap: var(--space-1);
    font-size: var(--text-sm);
  }
  .viewport {
    flex: 1;
    min-width: 0;
    overflow-x: auto;
    scrollbar-width: none;
  }
  .items {
    width: max-content;
    gap: 2px;
    height: 28px;
  }
  button {
    flex: none;
    height: 26px;
    gap: 6px;
    padding: 0 var(--space-2);
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--text);
    font: inherit;
    white-space: nowrap;
    cursor: default;
  }
  button:hover { background: var(--fill-hover); }
  button:active { background: var(--fill-active); }
  button:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  button span {
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 16ch;
  }
  .parent span { max-width: min(14ch, 18vw); }
  .all, .parent { font-weight: var(--weight-medium); }
  .all :global(svg) { color: var(--accent); }
  .divider { width: 1px; height: 14px; background: var(--border-strong); }
  .hint { padding: 0 var(--space-2); color: var(--text-secondary); white-space: nowrap; }
</style>
