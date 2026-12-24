<script lang="ts">
  import { tick } from 'svelte'
  import Icon from './Icon.svelte'
  import IconButton from './IconButton.svelte'
  import { handleTabKey } from './keyboard'
  import { ghostOut, playFlip, snapshot } from './motion'
  import { dropIndex, sortable } from './sortable'
  import Tab from './Tab.svelte'
  import type { TabData } from './types'

  let {
    tabs,
    activeId,
    aiPanelOpen = false,
    trafficLights = true,
    privateWindow = false,
    onselect,
    onclose,
    onadd,
    onreorder,
    ondragout,
    onplace,
    onmove,
    ontogglemute,
    ontabmenu,
    onai,
    onmenu,
  }: {
    tabs: TabData[]
    activeId: string | null
    aiPanelOpen?: boolean
    /** Оставить место под кнопки окна macOS (в полноэкранном режиме их нет). */
    trafficLights?: boolean
    privateWindow?: boolean
    onselect: (id: string, options?: { keepFocus?: boolean }) => void
    onclose: (id: string) => void
    onadd: () => void
    onreorder: (ids: string[]) => void
    /** Вкладку вытащили из полосы и отпустили в точке окна. */
    ondragout?: (id: string, x: number, y: number) => void
    /** Место вкладки, перенесённой из другого окна. */
    onplace?: (id: string, index: number) => void
    /** Сдвиг вкладки с клавиатуры (Alt+Shift+←/→). */
    onmove: (id: string, delta: -1 | 1) => void
    ontogglemute: (id: string) => void
    ontabmenu?: (id: string, x: number, y: number) => void
    onai?: () => void
    onmenu?: () => void
  } = $props()

  const pinned = $derived(tabs.filter((t) => t.pinned))
  const regular = $derived(tabs.filter((t) => !t.pinned))

  let strip: HTMLElement | undefined
  let scroller: HTMLElement
  let list: HTMLElement

  /* ---- Ширины застывают при закрытии мышью, пока курсор в полосе (как в Chrome):
          следующая кнопка закрытия оказывается под курсором. ---- */
  let frozenWidth = $state<number | null>(null)

  function close(id: string, e?: MouseEvent | KeyboardEvent) {
    const el = strip?.querySelector<HTMLElement>(`[data-flip-id="${id}"]`)
    if (el && e instanceof MouseEvent && e.detail > 0 && !el.classList.contains('pinned')) {
      frozenWidth = el.getBoundingClientRect().width
    }
    onclose(id)
  }

  /* ---- Движение: список меняет владелец (ядро отвечает позже, вкладки меняют и меню, и
          клавиши), поэтому анимируем сам приход нового списка, а не действие. ---- */
  let shownOrder: string[] = []
  /** Перетаскивание доводит вкладку до места само (sortable.ts). */
  let settledByDrag = false

  $effect.pre(() => {
    const order = tabs.map((t) => (t.pinned ? `${t.id} pinned` : t.id))
    const ids = new Set(tabs.map((t) => t.id))
    const changed = order.length !== shownOrder.length || order.some((key, i) => key !== shownOrder[i])
    shownOrder = order
    const root = strip
    if (!root || !changed) return
    if (settledByDrag) {
      settledByDrag = false
      return
    }
    // DOM ещё прежний: запоминаем места, закрытые вкладки оставляем гаснуть «призраками».
    const before = snapshot(root)
    for (const el of root.querySelectorAll<HTMLElement>('[data-flip-id]')) {
      // Призрак растягивает прокрутку: когда его не станет, края измеряем заново.
      if (!ids.has(el.dataset.flipId!)) void ghostOut(el, el.parentElement!).then(measureOverflow)
    }
    void tick().then(() => playFlip(root, before))
  })

  function reorder(ids: string[]) {
    settledByDrag = true
    onreorder(ids)
  }

  /** Ставит вкладку, перенесённую из другого окна, туда, где её отпустили. */
  export async function placeTab(id: string, x: number) {
    await tick()
    const spans = tabs.filter((t) => t.id !== id).map((t) => {
      const r = strip!.querySelector(`#tab-${t.id}`)!.getBoundingClientRect()
      return { start: r.left, size: r.width }
    })
    onplace?.(id, dropIndex(spans, x))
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
      strip?.querySelector(`[data-flip-id="${id}"]`)?.scrollIntoView({ block: 'nearest', inline: 'nearest' }),
    )
  })

  /* ---- Клавиатура (keyboard.ts) ---- */
  const focusTab = (id: string | null) => strip?.querySelector<HTMLElement>(`#tab-${id}`)?.focus()

  function onkeydown(e: KeyboardEvent, id: string) {
    handleTabKey(e, id, tabs.map((t) => t.id), 'x', {
      select: (next) => {
        onselect(next, { keepFocus: true })
        focusTab(next)
      },
      close,
      move: async (moved, delta) => {
        onmove(moved, delta)
        await tick()
        focusTab(moved)
      },
    })
  }
</script>

<div
  class="strip"
  role="group"
  aria-label={privateWindow ? 'Полоса вкладок, приватное окно' : 'Полоса вкладок'}
  bind:this={strip}
  class:frozen={frozenWidth !== null}
  style:--tab-frozen={frozenWidth !== null ? `${frozenWidth}px` : null}
  onpointerleave={() => (frozenWidth = null)}
>
  <!-- Место под «светофор» macOS -->
  <div class="traffic-space" class:none={!trafficLights}></div>

  {#if privateWindow}
    <span class="private" title="Приватное окно">
      <Icon name="mask" /><span class="private-name">Приватное окно</span>
    </span>
  {/if}

  <div class="tabs" role="tablist" aria-label="Вкладки" aria-orientation="horizontal">
    {#if pinned.length}
      <div class="pinned-list" use:sortable={{ axis: 'x', onreorder: reorder, ondragout, outside: '.strip' }}>
        {#each pinned as tab (tab.id)}
          <Tab
            {tab}
            variant="pinned"
            active={tab.id === activeId}
            focusable={tab.id === activeId}
            {onselect}
            onclose={close}
            {ontogglemute}
            onmenu={ontabmenu}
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
      <div class="list" bind:this={list} use:sortable={{ axis: 'x', onreorder: reorder, ondragout, outside: '.strip' }}>
        {#each regular as tab (tab.id)}
          <Tab
            {tab}
            active={tab.id === activeId}
            focusable={tab.id === activeId}
            {onselect}
            onclose={close}
            {ontogglemute}
            onmenu={ontabmenu}
            {onkeydown}
          />
        {/each}
      </div>
    </div>
  </div>

  <IconButton icon="plus" label="Новая вкладка" onclick={onadd} />

  <div class="drag-space"></div>

  {#if onai}
    <IconButton icon="sparkle" label="ИИ-панель" tone="ai" pressed={aiPanelOpen} onclick={onai} />
  {/if}
  {#if onmenu}
    <IconButton icon="more" label="Меню" onclick={onmenu} />
  {/if}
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

  .strip > :global(*:not(.traffic-space, .drag-space, .private)) {
    -webkit-app-region: no-drag;
  }

  .traffic-space {
    flex: none;
    width: 78px;
    height: 100%;
  }

  .strip .traffic-space.none {
    width: var(--space-1);
  }

  .private {
    display: flex;
    flex: none;
    align-items: center;
    gap: var(--space-1);
    height: 24px;
    margin-right: var(--space-1);
    padding: 0 var(--space-2);
    border-radius: var(--radius-full);
    background: var(--text);
    color: var(--bg);
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    white-space: nowrap;
    user-select: none;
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

  .pinned-list > :global(.tab) {
    flex: none;
    width: 36px;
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

  /* Ширина: делят место поровну, 120–220px; меньше — прокрутка. width нужен, чтобы ширина
     всего списка не зависела от длины заголовков: иначе полоса дёргалась бы при их смене. */
  .list > :global(.tab) {
    flex: 1 1 220px;
    width: 220px;
    min-width: var(--tab-min, 120px);
    max-width: 220px;
  }

  .frozen .list > :global(.tab) {
    flex: 0 0 var(--tab-frozen);
    width: var(--tab-frozen);
    max-width: var(--tab-frozen);
  }

  @container chrome (max-width: 720px) {
    .list {
      --tab-min: 76px;
    }

    .traffic-space {
      width: 72px;
    }

    /* Остаётся значок; подпись по-прежнему читает VoiceOver. */
    .private-name {
      position: absolute;
      clip-path: inset(50%);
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

  /* Вытащена из полосы: отпустят — уедет в другое окно. */
  .strip :global(.dragged-out) {
    opacity: 0.45;
  }
</style>
