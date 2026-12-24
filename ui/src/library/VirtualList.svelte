<script lang="ts" generics="T">
  /*
   * Длинный список: в странице только строки рядом с видимыми, поэтому 10 тысяч записей
   * стоят столько же, сколько 30. Высоту строки знает владелец.
   * Клавиатура: в списке одна остановка Tab, дальше ↑/↓, PageUp/PageDown, Home/End.
   */
  import { tick, type Snippet } from 'svelte'

  let {
    items,
    label,
    key,
    height,
    isHeader = () => false,
    row,
    more = false,
    onmore,
  }: {
    items: readonly T[]
    label: string
    key: (item: T) => string
    height: (item: T) => number
    /** Заголовок группы: фокус его пропускает, при прокрутке он держится сверху. */
    isHeader?: (item: T) => boolean
    /** Главный элемент строки получает `tabindex` и атрибут `data-main`. */
    row: Snippet<[item: T, tabindex: 0 | -1]>
    more?: boolean
    onmore?: () => void
  } = $props()

  const SPARE = 6

  let view: HTMLElement
  let top = $state(0)
  let size = $state(0)
  /** Строка, на которой стоит фокус или остановился в прошлый раз. */
  let current = $state<string | null>(null)

  const offsets = $derived.by(() => {
    const out = new Float64Array(items.length + 1)
    for (let i = 0; i < items.length; i++) out[i + 1] = out[i] + height(items[i])
    return out
  })
  const total = $derived(offsets[items.length])

  /** Строка на высоте `y`. */
  function at(y: number): number {
    let lo = 0
    let hi = items.length - 1
    while (lo < hi) {
      const mid = (lo + hi + 1) >> 1
      if (offsets[mid] <= y) lo = mid
      else hi = mid - 1
    }
    return lo
  }

  const step = (from: number, delta: 1 | -1): number => {
    let i = from
    while (i >= 0 && i < items.length && isHeader(items[i])) i += delta
    return i >= 0 && i < items.length ? i : -1
  }

  const first = $derived(at(top))
  const from = $derived(Math.max(0, first - SPARE))
  const to = $derived(Math.min(items.length, at(top + size) + 1 + SPARE))
  const found = $derived(current === null ? -1 : items.findIndex((item) => key(item) === current))
  const stop = $derived(found >= 0 ? found : step(0, 1))

  /** Строка с фокусом остаётся в странице, даже если её прокрутили далеко. */
  const shown = $derived.by(() => {
    const out: number[] = []
    if (stop >= 0 && stop < from) out.push(stop)
    for (let i = from; i < to; i++) out.push(i)
    if (stop >= to) out.push(stop)
    return out
  })

  const stuck = $derived.by(() => {
    let i = Math.min(first, items.length - 1)
    while (i >= 0 && !isHeader(items[i])) i--
    return i >= 0 && offsets[i] < top ? items[i] : null
  })

  // Долистали почти до конца: просим ещё, один раз на каждую присланную часть.
  // Сравниваем сам список, а не длину: после удаления он бывает новым, но той же длины.
  let asked: readonly T[] | null = null
  $effect(() => {
    if (more && to >= items.length - 20 && asked !== items) {
      asked = items
      onmore?.()
    }
  })

  async function focusRow(i: number) {
    if (i < 0) return
    current = key(items[i])
    const pad = items.some(isHeader) ? 40 : 0
    if (offsets[i] - pad < view.scrollTop) view.scrollTop = offsets[i] - pad
    else if (offsets[i + 1] > view.scrollTop + view.clientHeight) view.scrollTop = offsets[i + 1] - view.clientHeight
    top = view.scrollTop
    await tick()
    view.querySelector<HTMLElement>(`[data-row="${CSS.escape(current!)}"] [data-main]`)?.focus({ preventScroll: true })
  }

  /** Фокус на соседа строки, которую сейчас удалят: удаление подтвердит владелец, и не сразу. */
  export async function focusBeside(id: string) {
    const i = items.findIndex((item) => key(item) === id)
    const next = step(i + 1, 1)
    await focusRow(next >= 0 ? next : step(i - 1, -1))
  }

  /** Фокус на строку с этим ключом или на первую. */
  export async function focusKey(id: string | null) {
    await tick()
    const i = items.findIndex((item) => key(item) === id)
    await focusRow(i >= 0 ? i : step(0, 1))
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.defaultPrevented || e.altKey || e.metaKey || e.ctrlKey || !(e.target as HTMLElement).closest('[data-row]')) return
    const page = Math.max(1, Math.floor(size / 48))
    const target: Record<string, () => number> = {
      ArrowDown: () => step(stop + 1, 1),
      ArrowUp: () => step(stop - 1, -1),
      PageDown: () => step(Math.min(items.length - 1, stop + page), -1),
      PageUp: () => step(Math.max(0, stop - page), 1),
      Home: () => step(0, 1),
      End: () => step(items.length - 1, -1),
    }
    if (!Object.hasOwn(target, e.key)) return
    e.preventDefault()
    void focusRow(target[e.key]())
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div
  class="view"
  role="list"
  aria-label={label}
  bind:this={view}
  bind:clientHeight={size}
  onscroll={() => (top = view.scrollTop)}
  {onkeydown}
  onfocusin={(e) => {
    const id = (e.target as HTMLElement).closest<HTMLElement>('[data-row]')?.dataset.row
    if (id !== undefined) current = id
  }}
>
  {#if stuck}<div class="stuck" aria-hidden="true"><div>{@render row(stuck, -1)}</div></div>{/if}
  <div class="all" style:height="{total}px">
    {#each shown as i (key(items[i]))}
      <div
        class="item"
        role="listitem"
        aria-setsize={more ? -1 : items.length}
        aria-posinset={i + 1}
        data-row={key(items[i])}
        style:height="{offsets[i + 1] - offsets[i]}px"
        style:transform="translateY({offsets[i]}px)"
      >
        {@render row(items[i], i === stop ? 0 : -1)}
      </div>
    {/each}
  </div>
</div>

<style>
  .view {
    position: relative;
    height: 100%;
    overflow-y: auto;
    /* Высоты точные, подправлять прокрутку браузеру незачем. */
    overflow-anchor: none;
  }

  .all {
    position: relative;
    contain: strict;
    width: 100%;
  }

  .item {
    position: absolute;
    top: 0;
    left: 0;
    width: 100%;
  }

  /* Нулевая высота: липкий заголовок не сдвигает строки. */
  .stuck {
    position: sticky;
    top: 0;
    z-index: 1;
    height: 0;
  }

  .stuck > div {
    background: var(--bg);
  }
</style>
