<script lang="ts">
  /*
   * Вертикальный режим: боковая панель с адресной строкой, закреплёнными
   * вкладками, группами (сворачиваются), списком вкладок и «+ Новая».
   * Свёрнутая панель — узкая колонка со значками (rail).
   */
  import { tick } from 'svelte'
  import AddressBar from './AddressBar.svelte'
  import BlockerBadge from './BlockerBadge.svelte'
  import Icon from './Icon.svelte'
  import IconButton from './IconButton.svelte'
  import { handleTabKey } from './keyboard'
  import { ghostOut, withFlip } from './motion'
  import { sortable } from './sortable'
  import Tab from './Tab.svelte'
  import type { TabData, TabGroup } from './types'

  let {
    tabs,
    groups,
    activeId,
    collapsed,
    aiPanelOpen = false,
    onselect,
    onclose,
    onadd,
    onreorder,
    onmove,
    ontogglemute,
    ontogglegroup,
    ontogglecollapse,
    onback,
    onforward,
    onreload,
    onstop,
    onnavigate,
    onbookmark,
    onblocker,
    onai,
    onsettings,
  }: {
    tabs: TabData[]
    groups: TabGroup[]
    activeId: string | null
    collapsed: boolean
    aiPanelOpen?: boolean
    onselect: (id: string) => void
    onclose: (id: string) => void
    onadd: () => void
    onreorder: (ids: string[]) => void
    onmove: (id: string, delta: -1 | 1) => void
    ontogglemute: (id: string) => void
    ontogglegroup: (id: string) => void
    ontogglecollapse: () => void
    onback: () => void
    onforward: () => void
    onreload: () => void
    onstop: () => void
    onnavigate: (input: string) => void
    onbookmark: () => void
    onblocker: () => void
    onai: () => void
    onsettings: () => void
  } = $props()

  const active = $derived(tabs.find((t) => t.id === activeId) ?? null)
  const pinned = $derived(tabs.filter((t) => t.pinned))
  const sections = $derived(
    groups
      .map((group) => ({ group, tabs: tabs.filter((t) => !t.pinned && t.groupId === group.id) }))
      .filter((s) => s.tabs.length > 0),
  )
  const loose = $derived(tabs.filter((t) => !t.pinned && !t.groupId))

  /** Порядок обхода с клавиатуры — как на экране, без вкладок свёрнутых групп. */
  const visibleOrder = $derived([
    ...pinned,
    ...sections.flatMap((s) => (s.group.collapsed && !collapsed ? [] : s.tabs)),
    ...loose,
  ].map((t) => t.id))

  let root: HTMLElement

  const containerOf = (id: string) =>
    root.querySelector(`[data-flip-id="${id}"]`)?.closest<HTMLElement>('[data-sortable]') ?? null

  async function close(id: string, e?: MouseEvent | KeyboardEvent) {
    const container = containerOf(id)
    const el = root.querySelector<HTMLElement>(`[data-flip-id="${id}"]`)
    if (el && container) ghostOut(el, container)
    await withFlip(container, () => onclose(id))
    if (e instanceof KeyboardEvent) focusActive()
  }

  async function add() {
    await withFlip(root.querySelector('.loose'), onadd)
  }

  function focusActive() {
    root.querySelector<HTMLElement>(`#tab-${activeId}`)?.focus()
  }

  function onkeydown(e: KeyboardEvent, id: string) {
    handleTabKey(e, id, visibleOrder, 'y', {
      select: async (next) => {
        onselect(next)
        await tick()
        focusActive()
      },
      close,
      move: async (moved, delta) => {
        await withFlip(containerOf(moved), () => onmove(moved, delta))
        focusActive()
      },
    })
  }

  /* Активная вкладка всегда видна в списке. */
  $effect(() => {
    const id = activeId
    if (!id) return
    void tick().then(() => root.querySelector(`[data-flip-id="${id}"]`)?.scrollIntoView({ block: 'nearest' }))
  })

  async function searchFromRail() {
    ontogglecollapse()
    await tick()
    root.querySelector<HTMLInputElement>('.address input')?.focus()
  }

  const tabProps = (tab: TabData) => ({
    tab,
    active: tab.id === activeId,
    focusable: tab.id === activeId,
    onselect,
    onclose: close,
    ontogglemute,
    onkeydown,
  })
</script>

<aside class="sidebar" class:collapsed bind:this={root} aria-label="Боковая панель">
  <div class="top">
    <div class="traffic-space"></div>
    <IconButton
      icon="sidebar"
      label={collapsed ? 'Развернуть боковую панель' : 'Свернуть боковую панель'}
      onclick={ontogglecollapse}
    />
    {#if !collapsed}
      <span class="grow"></span>
      <IconButton icon="back" label="Назад" disabled={!active?.canGoBack} onclick={onback} />
      <IconButton icon="forward" label="Вперёд" disabled={!active?.canGoForward} onclick={onforward} />
      {#if active?.loading}
        <IconButton icon="close" label="Остановить загрузку" onclick={onstop} />
      {:else}
        <IconButton icon="reload" label="Обновить" disabled={!active?.url} onclick={onreload} />
      {/if}
    {/if}
  </div>

  {#key collapsed}
    <div class="body">
      {#if collapsed}
        <div class="rail-search">
          <IconButton icon="search" label="Поиск или адрес" onclick={searchFromRail} />
        </div>
      {:else}
        <div class="address-wrap">
          {#key active?.id}
            <AddressBar url={active?.url ?? ''} compact autofocus={!!active && !active.url} {onnavigate}>
              {#snippet trailing()}
                {#if active?.url}
                  <BlockerBadge count={active.blocked} onclick={onblocker} />
                  <IconButton
                    icon="star"
                    size={24}
                    tone="accent"
                    label={active.bookmarked ? 'Убрать из закладок' : 'Добавить в закладки'}
                    pressed={active.bookmarked}
                    onclick={onbookmark}
                  />
                {/if}
              {/snippet}
            </AddressBar>
          {/key}
        </div>
      {/if}

      <div class="scroll" role="tablist" aria-label="Вкладки" aria-orientation="vertical">
        {#if pinned.length}
          <div
            class="pinned-grid"
            use:sortable={{ axis: collapsed ? 'y' : 'x', onreorder, disabled: !collapsed && pinned.length > 4 }}
          >
            {#each pinned as tab (tab.id)}
              <Tab {...tabProps(tab)} variant="pinned" />
            {/each}
          </div>
        {/if}

        {#each sections as { group, tabs: groupTabs } (group.id)}
          <section class="group" aria-label="Группа {group.title}">
            {#if !collapsed}
              <button
                type="button"
                class="group-head"
                aria-expanded={!group.collapsed}
                onclick={() => ontogglegroup(group.id)}
              >
                <span class="chevron" class:open={!group.collapsed}><Icon name="chevron" size={12} /></span>
                <span class="group-title">{group.title}</span>
                <span class="group-count">{groupTabs.length}</span>
              </button>
            {:else}
              <div class="rail-divider" title={group.title}></div>
            {/if}
            {#if !group.collapsed || collapsed}
              <div class="list" use:sortable={{ axis: 'y', onreorder }}>
                {#each groupTabs as tab (tab.id)}
                  <Tab {...tabProps(tab)} variant={collapsed ? 'pinned' : 'row'} />
                {/each}
              </div>
            {/if}
          </section>
        {/each}

        {#if sections.length && loose.length}
          <div class="divider"></div>
        {/if}

        <div class="list loose" use:sortable={{ axis: 'y', onreorder }}>
          {#each loose as tab (tab.id)}
            <Tab {...tabProps(tab)} variant={collapsed ? 'pinned' : 'row'} />
          {/each}
        </div>

        {#if collapsed}
          <div class="rail-add"><IconButton icon="plus" label="Новая вкладка" onclick={add} /></div>
        {:else}
          <button type="button" class="new-tab" onclick={add}>
            <Icon name="plus" size={14} />
            <span>Новая вкладка</span>
          </button>
        {/if}
      </div>
    </div>
  {/key}

  <div class="bottom">
    {#if collapsed}
      <IconButton icon="sparkle" label="ИИ-панель" tone="ai" pressed={aiPanelOpen} onclick={onai} />
    {:else}
      <button type="button" class="ai-btn" aria-pressed={aiPanelOpen} onclick={onai}>
        <Icon name="sparkle" size={14} />
        <span>Спросить ИИ</span>
      </button>
    {/if}
    <IconButton icon="gear" label="Настройки" onclick={onsettings} />
  </div>
</aside>

<style>
  .sidebar {
    display: flex;
    flex-direction: column;
    width: 260px;
    height: 100%;
    min-height: 0;
    padding: 0 var(--space-2) var(--space-2);
  }

  .sidebar.collapsed {
    width: 76px;
    align-items: stretch;
  }

  .top {
    display: flex;
    align-items: center;
    gap: 2px;
    height: 40px;
    flex: none;
    -webkit-app-region: drag;
  }

  .top > :global(button) {
    -webkit-app-region: no-drag;
  }

  .traffic-space {
    flex: none;
    width: 70px;
  }

  .collapsed .top {
    flex-direction: column;
    align-items: center;
    height: auto;
    padding-top: 30px;
  }

  .collapsed .traffic-space {
    display: none;
  }

  .grow {
    flex: 1;
  }

  /* Тело панели появляется плавно при сворачивании и разворачивании. */
  .body {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
    animation: fade-in var(--duration) var(--ease);
  }

  .address-wrap {
    margin: var(--space-1) 0 var(--space-3);
  }

  .rail-search,
  .rail-add {
    display: grid;
    place-items: center;
    margin: var(--space-1) 0;
  }

  .scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overflow-x: hidden;
    scrollbar-width: none;
  }

  .scroll::-webkit-scrollbar {
    display: none;
  }

  .pinned-grid {
    position: relative;
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: var(--space-1);
    margin-bottom: var(--space-3);
  }

  .collapsed .pinned-grid {
    grid-template-columns: 1fr;
    padding-bottom: var(--space-2);
    border-bottom: 1px solid var(--border);
  }

  .pinned-grid :global(.tab) {
    height: 40px;
    border-radius: var(--radius);
  }

  /* Плитки закреплённых: подложка без анимации цвета — отдельный слой. */
  .pinned-grid :global(.tab:not(.active))::before {
    opacity: 1;
  }

  .list {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .collapsed .list :global(.tab) {
    height: 36px;
  }

  .group {
    margin-bottom: var(--space-1);
  }

  .group-head {
    position: relative;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    width: 100%;
    height: 28px;
    padding: 0 var(--space-2);
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--text-secondary);
    font: inherit;
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    text-align: left;
  }

  .group-head::before {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: inherit;
    background: var(--fill-hover);
    opacity: 0;
    transition: opacity var(--duration-fast) var(--ease);
  }

  .group-head:hover::before {
    opacity: 1;
  }

  .group-head:focus-visible,
  .new-tab:focus-visible,
  .ai-btn:focus-visible {
    outline: 2px solid var(--focus-ring);
    outline-offset: -2px;
  }

  .group-head > * {
    position: relative;
  }

  .chevron {
    display: grid;
    color: var(--accent-text);
    transition: transform var(--duration) var(--ease);
  }

  .chevron.open {
    transform: rotate(90deg);
  }

  .group-title {
    flex: 1;
  }

  .group-count {
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
  }

  .group .list {
    padding-left: var(--space-2);
    margin-left: var(--space-3);
    border-left: 1px solid var(--accent-border);
  }

  .collapsed .group .list {
    padding-left: 0;
    margin-left: 0;
    border-left: 0;
  }

  .rail-divider {
    height: 2px;
    margin: var(--space-2) var(--space-3);
    border-radius: var(--radius-full);
    background: var(--accent-border);
  }

  .divider {
    height: 1px;
    margin: var(--space-2) var(--space-2);
    background: var(--border);
  }

  .new-tab,
  .ai-btn {
    position: relative;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    width: 100%;
    height: 32px;
    margin-top: 2px;
    padding: 0 var(--space-3);
    border: 0;
    border-radius: var(--radius);
    background: transparent;
    color: var(--text-secondary);
    font: inherit;
    text-align: left;
  }

  .new-tab::before,
  .ai-btn::before {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: inherit;
    background: var(--fill-hover);
    opacity: 0;
    transition: opacity var(--duration-fast) var(--ease);
  }

  .new-tab:hover::before,
  .ai-btn:hover::before {
    opacity: 1;
  }

  .new-tab > *,
  .ai-btn > * {
    position: relative;
  }

  .bottom {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    flex: none;
    padding-top: var(--space-2);
    border-top: 1px solid var(--border);
  }

  .collapsed .bottom {
    flex-direction: column;
  }

  .ai-btn {
    flex: 1;
    width: auto;
    margin: 0;
    color: var(--ai-text);
  }

  .ai-btn::before {
    background: var(--ai-soft);
  }

  .ai-btn[aria-pressed='true']::before {
    opacity: 1;
  }

  /* Перетаскивание */
  .sidebar :global([data-sortable].sorting [data-sort-id]:not(.dragging)) {
    transition: transform var(--duration) var(--ease);
  }

  .sidebar :global([data-sortable].sort-settling [data-sort-id]) {
    transition: none;
  }

  .sidebar :global(.dragging) {
    z-index: 2;
  }

  @keyframes fade-in {
    from {
      opacity: 0;
    }
  }
</style>
