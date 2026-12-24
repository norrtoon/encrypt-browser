<script lang="ts">
  /*
   * Закладки: содержимое одной папки, путь к ней сверху. Поиск идёт по всем папкам.
   * Клавиатура: Enter открывает, Backspace — на уровень выше, Delete удаляет,
   * Alt+Shift+↑/↓ переставляет (как вкладки).
   */
  import { tick } from 'svelte'
  import Favicon from '../chrome/Favicon.svelte'
  import Icon from '../chrome/Icon.svelte'
  import { displayTitle, urlParts } from '../chrome/url'
  import Dialog from '../settings/Dialog.svelte'
  import { count, safeHref } from '../text'
  import BookmarkForm from './BookmarkForm.svelte'
  import Menu, { type MenuItem } from './Menu.svelte'
  import { buildTree, folderOptions, linksIn, pathTo, searchBookmarks } from './tree'
  import type { Bookmark, BookmarkActions, BookmarkDraft } from './types'
  import VirtualList from './VirtualList.svelte'

  let { list, query, actions }: { list: Bookmark[]; query: string; actions: BookmarkActions } = $props()

  let opened = $state<string | null>(null)
  const searching = $derived(query.trim() !== '')
  const tree = $derived(buildTree(list))
  const byId = $derived(new Map(list.map((b) => [b.id, b])))
  const path = $derived(pathTo(byId, opened))
  // Папку удалили, пока она открыта: показываем верхний уровень.
  const folder = $derived(path.at(-1)?.id ?? null)
  const items = $derived(searching ? searchBookmarks(list, query) : [...(tree.get(folder) ?? [])])

  let view = $state<ReturnType<typeof VirtualList<Bookmark>>>()
  let menu: ReturnType<typeof Menu>
  let editing = $state<{ draft: BookmarkDraft; heading: string; moving: boolean } | null>(null)
  /** Что сказать о последнем удалении; пока видно, его можно отменить. */
  let removed = $state<{ text: string; id: string } | null>(null)

  const nameOf = (b: Bookmark) => (b.url === null ? b.title || 'Без названия' : displayTitle(b.title, b.url))

  function enter(id: string | null, from: string | null = null) {
    opened = id
    void view?.focusKey(from)
  }

  async function remove(b: Bookmark) {
    const inside = b.url === null ? linksIn(tree, b.id) : 0
    await view?.focusBeside(b.id)
    actions.onremove(b.id)
    removed = {
      id: b.id,
      text:
        b.url === null
          ? `Папка «${nameOf(b)}» удалена${inside ? `, в ней ${count(inside, 'закладка', 'закладки', 'закладок')}` : ''}.`
          : `Закладка «${nameOf(b)}» удалена.`,
    }
  }

  function undo() {
    if (!removed) return
    const { id } = removed
    removed = null
    actions.onundo()
    void tick().then(() => view?.focusKey(id))
  }

  async function reorder(b: Bookmark, delta: -1 | 1) {
    actions.onreorder(b.id, delta)
    await view?.focusKey(b.id)
  }

  const edit = (b: Bookmark, moving = false) =>
    (editing = {
      draft: { id: b.id, parent: b.parent, title: b.title, url: b.url },
      heading: moving ? `Переместить «${nameOf(b)}»` : b.url === null ? 'Изменить папку' : 'Изменить закладку',
      moving,
    })
  const create = (url: string | null) =>
    (editing = {
      draft: { id: null, parent: folder, title: '', url },
      heading: url === null ? 'Новая папка' : 'Новая закладка',
      moving: false,
    })

  function showMenu(b: Bookmark, at: HTMLElement | { x: number; y: number }) {
    const siblings = tree.get(b.parent) ?? []
    const i = siblings.indexOf(b)
    const { url } = b
    const entries: MenuItem[] = [
      ...(url === null ? [] : [{ label: 'Открыть в новой вкладке', run: () => actions.onopen(url, { newTab: true }) }]),
      { label: 'Изменить…', run: () => edit(b), divider: url !== null },
      { label: 'Переместить в папку…', run: () => edit(b, true) },
      ...(searching || i <= 0 ? [] : [{ label: 'Выше', run: () => void reorder(b, -1) }]),
      ...(searching || i === siblings.length - 1 ? [] : [{ label: 'Ниже', run: () => void reorder(b, 1) }]),
      { label: 'Удалить', run: () => void remove(b), danger: true, divider: true },
    ]
    void menu.open(`Действия: ${nameOf(b)}`, entries, at)
  }

  function onkeydown(e: KeyboardEvent, b: Bookmark) {
    if (e.altKey && e.shiftKey && (e.key === 'ArrowUp' || e.key === 'ArrowDown')) {
      e.preventDefault()
      if (!searching) void reorder(b, e.key === 'ArrowUp' ? -1 : 1)
    } else if (e.key === 'Delete') {
      e.preventDefault()
      void remove(b)
    } else if (e.key === 'Backspace' && !searching && folder !== null) {
      e.preventDefault()
      enter(path.at(-2)?.id ?? null, folder)
    }
  }

  const open = (e: MouseEvent, url: string) => {
    e.preventDefault()
    actions.onopen(url, { newTab: e.metaKey || e.button === 1 })
  }
</script>

<svelte:window
  onkeydown={(e) => {
    if (e.metaKey && !e.shiftKey && e.code === 'KeyZ' && removed && !(e.target instanceof HTMLInputElement)) {
      e.preventDefault()
      undo()
    }
  }}
/>

<div class="bar">
  <h2>
    {#if searching || folder === null}
      Закладки
    {:else}
      <nav aria-label="Путь к папке">
        <button type="button" onclick={() => enter(null, path[0].id)}>Закладки</button>
        {#each path as p, i (p.id)}
          <span aria-hidden="true">/</span>
          {#if i < path.length - 1}
            <button type="button" onclick={() => enter(p.id, path[i + 1].id)}>{nameOf(p)}</button>
          {:else}
            <span class="here" aria-current="page">{nameOf(p)}</span>
          {/if}
        {/each}
      </nav>
    {/if}
  </h2>
  {#if !searching}
    <button type="button" class="btn" onclick={() => create(null)}>Новая папка</button>
    <button type="button" class="btn" onclick={() => create('')}>Добавить</button>
  {/if}
</div>

{#if items.length}
  <div class="list">
    <VirtualList
      bind:this={view}
      {items}
      label={searching ? 'Найдено в закладках' : 'Закладки'}
      key={(b) => b.id}
      height={() => 40}
    >
      {#snippet row(b, tabindex)}
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div
          class="row"
          oncontextmenu={(e) => {
            e.preventDefault()
            showMenu(b, { x: e.clientX, y: e.clientY })
          }}
          onkeydown={(e) => onkeydown(e, b)}
        >
          {#if b.url === null}
            {@const inside = linksIn(tree, b.id)}
            <span class="folder"><Icon name="folder" /></span>
            <button
              type="button"
              class="main"
              data-main
              {tabindex}
              aria-label="Папка {nameOf(b)}, {count(inside, 'закладка', 'закладки', 'закладок')}"
              onclick={() => enter(b.id)}
            >
              <span class="title">{nameOf(b)}</span>
              <span class="side">{inside}</span>
            </button>
          {:else}
            {@const url = b.url}
            <Favicon {url} icon={b.favicon} color={null} />
            <a
              class="main"
              data-main
              {tabindex}
              href={safeHref(url)}
              title={url}
              onclick={(e) => open(e, url)}
              onauxclick={(e) => e.button === 1 && open(e, url)}
            >
              <span class="title">{nameOf(b)}</span>
              <span class="side"
                >{urlParts(url)?.host}{#if searching && b.parent !== null}
                  · {pathTo(byId, b.parent).map(nameOf).join(' / ')}{/if}</span
              >
            </a>
          {/if}
          <button
            type="button"
            class="more"
            {tabindex}
            aria-label="Действия: {nameOf(b)}"
            aria-haspopup="menu"
            onclick={(e) => showMenu(b, e.currentTarget)}><Icon name="more" size={14} /></button
          >
        </div>
      {/snippet}
    </VirtualList>
  </div>
{:else}
  <div class="blank">
    {#if searching}
      <h3>Ничего не нашлось</h3>
      <p>Поиск смотрит названия и адреса во всех папках.</p>
    {:else if folder !== null}
      <h3>В папке пусто</h3>
      <p>Добавьте закладку или переместите сюда готовую.</p>
    {:else}
      <h3>Закладок пока нет</h3>
      <p>Нажмите звёздочку в адресной строке, и страница появится здесь.</p>
    {/if}
  </div>
{/if}

<div class="undo" role="status">
  {#if removed}
    <div class="toast">
      <span>{removed.text}</span>
      <button type="button" class="btn quiet" onclick={undo}>Отменить</button>
      <button type="button" class="btn quiet close" aria-label="Скрыть сообщение" onclick={() => (removed = null)}
        ><Icon name="close" size={12} /></button
      >
    </div>
  {/if}
</div>

<Menu bind:this={menu} />

{#if editing}
  {@const { draft, heading, moving } = editing}
  <Dialog title={heading} onclose={() => (editing = null)}>
    <BookmarkForm
      {draft}
      {moving}
      folders={folderOptions(tree, draft.url === null ? draft.id : null)}
      save={moving ? 'Переместить' : draft.id === null ? 'Добавить' : 'Сохранить'}
      cancel="Отмена"
      onsave={(d) => {
        editing = null
        removed = null
        actions.onsave(d)
      }}
      oncancel={() => (editing = null)}
    />
  </Dialog>
{/if}

<style>
  h2 nav {
    display: flex;
    gap: var(--space-2);
    min-width: 0;
    padding: 0;
  }

  h2 nav > * {
    flex: 0 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  h2 nav > [aria-hidden] {
    flex: none;
    color: var(--text-muted);
    font-weight: var(--weight-regular);
  }

  h2 button {
    padding: 0;
    border: 0;
    border-radius: var(--radius-xs);
    background: none;
    color: var(--text-secondary);
    font: inherit;
    white-space: nowrap;
  }

  h2 button:hover {
    color: var(--text);
  }

  h2 .here {
    flex-shrink: 0.3;
  }

  .folder {
    color: var(--accent-text);
  }

  .undo {
    position: absolute;
    right: 0;
    bottom: var(--space-4);
    left: 0;
    display: grid;
    justify-items: center;
    pointer-events: none;
  }

  .toast {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    max-width: calc(100% - var(--space-8));
    padding: var(--space-1) var(--space-1) var(--space-1) var(--space-4);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--surface-overlay);
    box-shadow: var(--shadow-lg);
    pointer-events: auto;
    animation: rise var(--duration) var(--ease);
  }

  .toast span {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .toast .btn {
    flex: none;
    color: var(--accent-text);
  }

  .toast .close {
    display: grid;
    place-items: center;
    padding: 0 var(--space-2);
    color: var(--text-secondary);
  }

  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(8px);
    }
  }
</style>
