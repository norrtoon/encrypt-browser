<script lang="ts">
  // Служебная вьюшка интерфейса над страницей сайта (SPEC §3): полоса вкладок (40) и панель
  // навигации (40), закладки (32) и линия (1). Высота вьюшки (113) задана в ядре: UI_BAR_HEIGHT в
  // crates/engine/src/mac/browser.rs.
  import DownloadsButton from './downloads/DownloadsButton.svelte'
  import DownloadsPopover, { POPOVER_WIDTH as PANEL, popoverHeight } from './downloads/DownloadsPopover.svelte'
  import { downloadActions, type Download } from './downloads/types'
  import BookmarkPopover, { POPOVER_HEIGHT, POPOVER_WIDTH } from './library/BookmarkPopover.svelte'
  import Menu, { type MenuItem } from './library/Menu.svelte'
  import { buildTree, folderOptions, linksIn } from './library/tree'
  import type { Bookmark, BookmarkDraft } from './library/types'
  import BookmarkBar from './chrome/BookmarkBar.svelte'
  import Icon from './chrome/Icon.svelte'
  import DuetPicker from './chrome/DuetPicker.svelte'
  import Comparison from './chrome/Comparison.svelte'
  import IconButton from './chrome/IconButton.svelte'
  import BrowserChrome from './chrome/BrowserChrome.svelte'
  import PermissionPrompt from './permissions/PermissionPrompt.svelte'
  import CaptureMark from './permissions/CaptureMark.svelte'
  import type { PermissionRequest } from './permissions/types'
  import { onEvent, send, type IpcEvent } from './chrome/ipc'
  import { Popup } from './chrome/popup'
  import { actions, browser } from './chrome/tabs.svelte'
  import SuggestionPopup from './suggest/SuggestionPopup.svelte'
  import { Suggestions } from './suggest/suggestions.svelte'
  import { setTheme } from './theme/theme'

  let chrome: ReturnType<typeof BrowserChrome> | undefined = $state()

  const popup = new Popup(send)
  const suggestions = new Suggestions(send, popup, SuggestionPopup)
  const pair = $derived(browser.tabs.filter(tab => tab.pane).sort((a, b) => a.pane! - b.pane!))
  const comparable = $derived(pair.length === 2 && pair.every(tab => /^https?:\/\//i.test(tab.url)))
  let request = 0

  function beside(button: HTMLElement) {
    suggestions.close()
    const others = browser.tabs.filter(tab => tab.id !== browser.activeId)
    const rect = button.getBoundingClientRect()
    const width = Math.min(320, innerWidth - 16)
    void popup.show(DuetPicker, {
      tabs: others,
      choose: (id?: number) => {
        popup.hide()
        send({ type: 'PairTabs', id })
      },
    }, { x: Math.max(8, rect.right - width), y: rect.bottom + 5, width, height: 84 + 48 * Math.min(6, others.length) }, true)
  }

  function comparePagesNow() {
    if (!comparable) return
    suggestions.close()
    const width = Math.min(632, innerWidth - 24)
    void popup.show(Comparison, {
      pair: pair.map(tab => ({ ...tab })), request: ++request, close: () => popup.hide(),
      resize: (height: number) => send({
        type: 'ShowPopup', x: Math.round((innerWidth - width) / 2), y: innerHeight + 8, width, height,
      }),
    }, { x: (innerWidth - width) / 2, y: innerHeight + 8, width, height: 396 }, true)
  }

  let downloads = $state.raw<Download[]>([])
  let permission = $state.raw<PermissionRequest | null>(null)
  let captures = $state.raw<Extract<IpcEvent, { type: 'Permissions' }>['captures']>([])
  let unseen = $state(false)
  let expanded = $state(false)
  let anchor: HTMLDivElement
  popup.onhide = () => (expanded = false)

  function showDownloads() {
    if (!downloads.length) return open('encrypt://downloads')
    if (expanded) return popup.hide()
    suggestions.close()
    unseen = false
    expanded = true
    const rect = anchor.getBoundingClientRect()
    void popup.show(DownloadsPopover, {
      get list() { return downloads },
      actions: downloadActions(send),
      onall: () => {
        popup.hide()
        open('encrypt://downloads')
      },
    }, { x: rect.right - PANEL, y: rect.bottom + 7, width: PANEL, height: popoverHeight(downloads.length) }, true)
  }

  let bookmarks = $state.raw<Bookmark[]>([])
  function open(url: string, newTab = false) {
    send(newTab ? { type: 'NewTab', url } : { type: 'Navigate', url })
  }
  let failed = $state(false)

  function prepareBookmark() {
    if (!suggestions.open) popup.prepareEditor()
  }
  const tree = $derived(buildTree(bookmarks))

  function star(tabId?: string) {
    // Для активной вкладки данные уже пришли вместе с панелью. При смене
    // стороны «Дуэта» сначала ждём подтверждения выбора вкладки от ядра.
    if (tabId && browser.activeId === tabId) {
      const url = browser.tabs.find(tab => tab.id === tabId)?.url
      const item = bookmarks.find(b => b.url === url)
      if (item) return editor(item.id, false)
    }
    actions.onbookmark?.()
  }

  function bookmarkMenu(item: Bookmark, rect: DOMRect, enter: () => void) {
    suggestions.close()
    expanded = false
    const { id, url } = item
    const siblings = tree.get(item.parent) ?? []
    const index = siblings.indexOf(item)
    const done = (run: () => void) => () => {
      popup.hide()
      run()
    }
    const remove = done(() => send({ type: 'EditBarBookmark', edit: { kind: 'Remove', id } }))
    const move = (delta: -1 | 1) => done(() => send({ type: 'EditBarBookmark', edit: { kind: 'Reorder', id, delta } }))
    const show = (inline: MenuItem[]) => {
      const width = 248
      const height = 10 + inline.length * 30 + inline.filter((row) => row.divider).length * 9
      void popup.show(Menu, { inline, name: item.title || 'Закладка' }, {
        x: Math.max(4, Math.min(rect.left, innerWidth - width - 4)), y: rect.bottom + 4, width, height,
      }, true)
    }
    const confirm = () => show([
      { label: 'Отмена', run: () => popup.hide() },
      { label: `Удалить папку и закладки (${linksIn(tree, id)})`, danger: true, run: remove },
    ])
    const entries: MenuItem[] = url === null
      ? [{ label: 'Открыть папку', run: done(enter) }]
      : [
          { label: 'Открыть', run: done(() => open(url)) },
          { label: 'Открыть в новой вкладке', run: done(() => open(url, true)) },
        ]
    entries.push({ label: 'Изменить…', divider: true, run: () => editor(id, false, rect) })
    if (index > 0) entries.push({ label: 'Переместить влево', run: move(-1) })
    if (index + 1 < siblings.length) entries.push({ label: 'Переместить вправо', run: move(1) })
    entries.push({ label: 'Удалить', danger: true, divider: true, run: tree.has(id) ? confirm : remove })
    show(entries)
  }

  function editor(id: string, added: boolean, source?: DOMRect) {
    const item = bookmarks.find((b) => b.id === id)
    const anchor = source ?? document.querySelector('.current .address')?.getBoundingClientRect()
    if (!item || !anchor) return
    suggestions.close()
    const { title, url, parent } = item
    const draft = { id, title, url, parent }
    const close = () => popup.hide()
    expanded = false
    void popup.show(BookmarkPopover, {
      draft, added, fromBar: !!source, folders: folderOptions(tree, id),
      onsave: (value: BookmarkDraft) => {
        // Звёздочка уже сохранила страницу. «Готово» без правок только закрывает форму.
        if (value.title !== title || value.url !== url || value.parent !== parent) {
          send({ type: source ? 'EditBarBookmark' : 'EditBookmark', edit: { kind: 'Save', ...value } })
        }
        close()
      },
      onremove: () => {
        send({ type: 'EditBookmark', edit: { kind: 'Remove', id } })
        close()
      },
      onclose: close,
    }, {
      x: source ? Math.max(4, Math.min(source.left, innerWidth - POPOVER_WIDTH - 4)) : Math.max(4, anchor.right - POPOVER_WIDTH),
      y: anchor.bottom + 5, width: POPOVER_WIDTH,
      height: source && url ? POPOVER_HEIGHT + 92 : POPOVER_HEIGHT,
    }, true)
  }

  // Ядро просит фокус в адресной строке (Cmd+T, Cmd+L), не приняло введённый адрес или
  // сообщает новую тему из настроек.
  $effect(() =>
    onEvent((event) => {
      if (event.type === 'Permissions') {
        permission = event.request
        captures = event.captures
      } else if (event.type === 'FocusAddressBar') chrome?.focusAddress(event.select)
      else if (event.type === 'PopupHidden') {
        popup.hide()
        suggestions.close()
      } else if (event.type === 'AddressUnsupported') chrome?.rejectAddress()
      else if (event.type === 'TabDropped') chrome?.placeTab(String(event.id), event.x)
      else if (event.type === 'ThemeChanged') setTheme(event.theme)
      else if (event.type === 'Downloads') {
        const resize = Math.min(downloads.length, 5) !== Math.min(event.items.length, 5)
        if (!event.items.length) unseen = false
        else if (!expanded && event.items.some((item, i) => item.state === 'done' && downloads[i]?.id === item.id && downloads[i].state !== 'done')) unseen = true
        downloads = event.items
        if (expanded && resize) {
          popup.hide()
          if (downloads.length) showDownloads()
        }
      } else if (event.type === 'Bookmarks') {
        bookmarks = event.items.map((item) => ({ ...item, favicon: null }))
        failed = false
      } else if (event.type === 'BookmarkEditor') editor(event.id, event.added)
      else if (event.type === 'BookmarkFailed') failed = true
      else suggestions.receive(event)
    }),
  )
</script>

{#snippet prompt()}
  {#if permission}
    <PermissionPrompt request={permission} ondecide={(id, decision) => send({ type: 'PermissionDecision', id, decision })} />
  {/if}
{/snippet}

{#snippet marks(id: string)}
  {@const capture = captures.find(c => String(c.tab) === id)}
  {#if capture}
    <CaptureMark camera={capture.camera} microphone={capture.microphone} onclick={() => send({ type: 'ShowPermissions' })} />
  {/if}
{/snippet}

{#snippet swapPanes()}
  <IconButton icon="swap" label="Поменять страницы местами" onclick={() => send({ type: 'SwapPanes' })} />
{/snippet}

{#snippet comparePages()}
  {#if comparable}
    <button class="duet compare" title="Сравнить текст на этом Mac" aria-label="Сравнить страницы" onclick={comparePagesNow}>
      <Icon name="compare" /><span>Сравнить</span>
    </button>
  {/if}
{/snippet}

{#snippet tools()}
  {#if pair.length}
    <button class="duet" title="Вернуться к одной странице, оставив обе вкладки" aria-label="Разъединить вкладки"
      onclick={() => send({ type: 'UnpairTabs' })}><Icon name="duet" /><span>По одной</span></button>
  {:else}
    <button class="duet" title="Открыть две вкладки рядом" aria-label="Открыть рядом"
      onclick={e => beside(e.currentTarget)}><Icon name="duet" /><span>Рядом</span></button>
  {/if}
  <span class="divider"></span>
  <IconButton icon="history" label="История" onclick={() => open('encrypt://history')} />
  <div bind:this={anchor}>
    <DownloadsButton list={downloads} {unseen} {expanded} onclick={showDownloads} />
  </div>
{/snippet}

{#snippet bookmarksBar()}
  <BookmarkBar {tree} prepare={prepareBookmark} menu={bookmarkMenu} items={bookmarks} tabs={browser.tabs} {open} />
{/snippet}

<BrowserChrome
  bind:this={chrome}
  tabs={browser.tabs}
  groups={[]}
  activeId={browser.activeId}
  layout="horizontal"
  sidebarCollapsed={false}
  fullscreen={browser.fullscreen}
  {suggestions}
  actions={{ ...actions, onbookmark: star }}
  nav={{ prepareBookmark, prompt: permission ? prompt : undefined, marks, tools, swapPanes, comparePages, navigatePane: (id, url) => send({ type: 'NavigatePane', id: Number(id), url }) }}
  {bookmarksBar}
/>

{#if failed}
  <button class="failure" onclick={() => (failed = false)}>Не удалось сохранить закладку ×</button>
{/if}

<style>
  .duet {
    display: flex;
    height: 28px;
    align-items: center;
    gap: 6px;
    padding: 0 8px;
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--text);
    font: var(--weight-medium) var(--text-sm) var(--font-ui);
    white-space: nowrap;
  }
  .compare { color: var(--accent-text); padding-inline: 5px; }
  .duet span { line-height: 1; }
  .duet:hover { background: var(--fill-hover); }
  .duet:focus-visible { outline: 2px solid var(--focus-ring); }
  .divider { height: 15px; width: 1px; margin: 0 4px; background: var(--border-strong); }
  @container chrome (max-width: 940px) {
    .duet span, .divider { display: none; }
    .duet { padding: 0 6px; }
  }
  .failure {
    position: fixed;
    top: var(--space-1);
    right: var(--space-2);
    z-index: 10;
    background: var(--surface-overlay);
    color: var(--text);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    padding: var(--space-2);
  }

  /* Вьюшка ровно по высоте полосы: прокрутка не нужна. */
  :global(html),
  :global(body) {
    overflow: hidden;
  }
</style>
