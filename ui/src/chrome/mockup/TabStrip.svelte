<script lang="ts">
  import { tick } from 'svelte'
  import IconButton from './IconButton.svelte'
  import { handleTabKey } from './keyboard'
  import { ghostOut, playFlip, snapshot } from './motion'
  import { sortable } from './sortable'
  import Tab from './Tab.svelte'
  import type { TabData } from './types'

  let {
    tabs,
    activeId,
    aiPanelOpen = false,
    onselect,
    onclose,
    onadd,
    onreorder,
    onmove,
    ontogglemute,
    onai,
    onmenu,
  }: {
    tabs: TabData[]
    activeId: string | null
    aiPanelOpen?: boolean
    onselect: (id: string) => void
    onclose: (id: string) => void
    onadd: () => void
    onreorder: (ids: string[]) => void
    /** Сдвиг вкладки с клавиатуры (Alt+Shift+←/→). */
    onmove: (id: string, delta: -1 | 1) => void
    ontogglemute: (id: string) => void
    onai: () => void
    onmenu: () => void
  } = $props()

  const pinned = $derived(tabs.filter((t) => t.pinned))
  const regular = $derived(tabs.filter((t) => !t.pinned))

  let strip: HTMLElement
  let scroller: HTMLElement
  let list: HTMLElement
  let pinnedList: HTMLElement | undefined = $state()

  /* ---- Ширины застывают при закрытии мышью, пока курсор в полосе (как в Chrome):
          следующая кнопка закрытия оказывается под курсором. ---- */
  let frozenWidth = $state<number | null>(null)

  async function close(id: string, e?: MouseEvent | KeyboardEvent) {
    const container = tabs.find((t) => t.id === id)?.pinned ? pinnedList! : list
    const el = container.querySelector<HTMLElement>(`[data-flip-id="${id}"]`)
    if (el && e instanceof MouseEvent && e.detail > 0 && !el.classList.contains('pinned')) {
      frozenWidth = el.getBoundingClientRect().width
    }
    const before = snapshot(container)
    if (el) ghostOut(el, container)
    const focusAfter = e instanceof KeyboardEvent
    onclose(id)
    await tick()
    playFlip(container, before)
    if (focusAfter) focusActive()
  }

  async function add() {
    const before = snapshot(list)
    onadd()
    await tick()
    playFlip(list, before)
  }

  /* ---- Переполнение: прокрутка колесом и мягкие края ---- */
  let overflowStart = $state(false)
  let overflowEnd = $state(false)

  function measureOverflow() {
    overflowStart = scroller.scrollLeft > 1
    overflowEnd = scroller.scrollLeft + scroller.clientWidth < scroller.scrollWidth - 1
  }

  $effect(() => {
    const ro = new ResizeObserver(measureOverflow)
    ro.observe(scroller)
    ro.observe(list)
    return () => ro.disconnect()
  })

  function onwheel(e: WheelEvent) {
    if (Math.abs(e.deltaY) > Math.abs(e.deltaX) && scroller.scrollWidth > scroller.clientWidth) {
      scroller.scrollLeft += e.deltaY
      e.preventDefault()
    }
  }

  /* Активная вкладка всегда видна. */
  $effect(() => {
    const id = activeId
    if (!id) return
    void tick().then(() =>
      strip.querySelector(`[data-flip-id="${id}"]`)?.scrollIntoView({ block: 'nearest', inline: 'nearest' }),
    )
  })

  /* ---- Клавиатура (keyboard.ts) ---- */
  function focusActive() {
    strip.querySelector<HTMLElement>(`#tab-${activeId}`)?.focus()
  }

  function onkeydown(e: KeyboardEvent, id: string) {
    handleTabKey(e, id, tabs.map((t) => t.id), 'x', {
      select: async (next) => {
        onselect(next)
        await tick()
        focusActive()
      },
      close,
      move: async (moved, delta) => {
        const container = tabs.find((t) => t.id === moved)?.pinned ? pinnedList! : list
        const before = snapshot(container)
        onmove(moved, delta)
        await tick()
        playFlip(container, before)
        focusActive()
      },
    })
  }
</script>

<div
  class="strip"
  role="group"
  aria-label="Полоса вкладок"
  bind:this={strip}
  class:frozen={frozenWidth !== null}
  style:--tab-frozen={frozenWidth !== null ? `${frozenWidth}px` : null}
  onpointerleave={() => (frozenWidth = null)}
>
  <!-- Место под «светофор» macOS -->
  <div class="traffic-space"></div>

  <div class="tabs" role="tablist" aria-label="Вкладки" aria-orientation="horizontal">
    {#if pinned.length}
      <div class="pinned-list" bind:this={pinnedList} use:sortable={{ axis: 'x', onreorder }}>
        {#each pinned as tab (tab.id)}
          <Tab
            {tab}
            variant="pinned"
            active={tab.id === activeId}
            focusable={tab.id === activeId}
            {onselect}
            onclose={close}
            {ontogglemute}
            {onkeydown}
          />
        {/each}
      </div>
    {/if}

    <div
      class="scroller"
      class:fade-start={overflowStart}
      class:fade-end={overflowEnd}
      bind:this={scroller}
      onscroll={measureOverflow}
      {onwheel}
    >
      <div class="list" bind:this={list} use:sortable={{ axis: 'x', onreorder }}>
        {#each regular as tab (tab.id)}
          <Tab
            {tab}
            active={tab.id === activeId}
            focusable={tab.id === activeId}
            {onselect}
            onclose={close}
            {ontogglemute}
            {onkeydown}
          />
        {/each}
      </div>
    </div>
  </div>

  <IconButton icon="plus" label="Новая вкладка" onclick={add} />

  <div class="drag-space"></div>

  <IconButton icon="sparkle" label="ИИ-панель" tone="ai" pressed={aiPanelOpen} onclick={onai} />
  <IconButton icon="more" label="Меню" onclick={onmenu} />
</div>

<style>
  .strip {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    height: 40px;
    padding: 0 var(--space-2) 0 0;
    /* Пустые места полосы таскают окно (frameless-окно CEF). */
    -webkit-app-region: drag;
  }

  .strip > :global(*:not(.traffic-space, .drag-space)) {
    -webkit-app-region: no-drag;
  }

  .traffic-space {
    flex: none;
    width: 78px;
    height: 100%;
  }

  .drag-space {
    flex: 1 0 var(--space-6);
    height: 100%;
  }

  .tabs {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    min-width: 0;
    flex: 0 1 auto;
  }

  .pinned-list {
    position: relative;
    display: flex;
    gap: 2px;
    padding-right: var(--space-1);
    margin-right: var(--space-1);
    border-right: 1px solid var(--border);
  }

  .scroller {
    position: relative;
    min-width: 0;
    flex: 0 1 auto;
    overflow-x: auto;
    overflow-y: hidden;
    scrollbar-width: none;
  }

  .scroller::-webkit-scrollbar {
    display: none;
  }

  /* Мягкие края, когда вкладки не помещаются (маска — только альфа, не цвет). */
  .scroller.fade-start {
    mask-image: linear-gradient(to right, transparent, black 24px);
  }

  .scroller.fade-end {
    mask-image: linear-gradient(to left, transparent, black 24px);
  }

  .scroller.fade-start.fade-end {
    mask-image: linear-gradient(to right, transparent, black 24px, black calc(100% - 24px), transparent);
  }

  .list {
    position: relative;
    display: flex;
    gap: 2px;
    padding: 5px 0;
  }

  /* Ширина: делят место поровну, 120–220px; меньше — прокрутка. */
  .list > :global(.tab) {
    flex: 1 1 220px;
    min-width: var(--tab-min, 120px);
    max-width: 220px;
  }

  .frozen .list > :global(.tab) {
    flex: 0 0 var(--tab-frozen);
    max-width: var(--tab-frozen);
  }

  @container chrome (max-width: 720px) {
    .list {
      --tab-min: 76px;
    }

    .traffic-space {
      width: 72px;
    }
  }

  /* Перетаскивание (классы ставит action sortable) */
  .strip :global([data-sortable].sorting [data-sort-id]:not(.dragging)) {
    transition: transform var(--duration) var(--ease);
  }

  .strip :global([data-sortable].sort-settling [data-sort-id]) {
    transition: none;
  }

  .strip :global(.dragging) {
    z-index: 2;
  }
</style>
