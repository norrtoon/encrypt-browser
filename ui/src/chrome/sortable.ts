/**
 * Перетаскивание для смены порядка (Svelte action).
 *
 *   <div use:sortable={{ axis: 'x', onreorder: (ids) => … }}>
 *     <div data-sort-id="a" data-flip-id="a">…</div>
 *
 * Перетаскиваемый элемент едет за указателем (transform), соседи плавно
 * расступаются (transform + transition). После отпускания вызывается onreorder
 * с новым порядком id, а элемент доезжает до своего места через FLIP.
 * Перетаскивание начинается после сдвига на 4px, так что обычный клик
 * по-прежнему выбирает вкладку. Esc отменяет перетаскивание.
 * С `ondragout` элемент можно вытащить из списка: за его пределами он бледнеет (класс
 * `dragged-out`), соседи возвращаются, а после отпускания вызывается `ondragout`.
 * У края прокручиваемого списка, за которым есть ещё элементы, список прокручивается сам.
 */
import { tick } from 'svelte'
import type { Action } from 'svelte/action'
import { playFlip, snapshot } from './motion'

export interface SortableOptions {
  axis: 'x' | 'y'
  onreorder: (ids: string[]) => void
  /** Элемент отпустили за пределами `outside` в точке окна (`x`, `y`). */
  ondragout?: (id: string, x: number, y: number) => void
  /** Селектор предка, за пределами которого элемент считается вытащенным. */
  outside?: string
  disabled?: boolean
}

const THRESHOLD = 4

/** Место элемента вдоль оси списка. */
export interface Span {
  start: number
  size: number
}

/**
 * Куда попадёт элемент `index`, если сдвинуть его на `moved` px: сдвиг в пределах списка
 * и новое место. `spans` — места элементов до перетаскивания, по порядку.
 */
export function dragTo(spans: readonly Span[], index: number, moved: number): { delta: number; target: number } {
  const self = spans[index]
  const last = spans[spans.length - 1]
  // Не даём утащить за пределы списка.
  const min = spans[0].start - self.start
  const max = last.start + last.size - (self.start + self.size)
  const delta = Math.min(max, Math.max(min, moved))
  // Сосед уступает место, когда ведущий край элемента перешёл его центр. По центру самого
  // элемента считать нельзя: у края списка он лишь сравнивается с центром последнего соседа.
  const center = (i: number) => spans[i].start + spans[i].size / 2
  let target = index
  if (delta > 0) {
    while (target < spans.length - 1 && self.start + self.size + delta > center(target + 1)) target++
  } else {
    while (target > 0 && self.start + delta < center(target - 1)) target--
  }
  return { delta, target }
}

/** Куда среди элементов `spans` встанет новый, отпущенный в точке `pointer`. */
export function dropIndex(spans: readonly Span[], pointer: number): number {
  return spans.filter((span) => span.start + span.size / 2 < pointer).length
}

/** На сколько нужно увести указатель за край, чтобы вытащить элемент, px. */
const DRAG_OUT = 24

/** Указатель вытащил элемент за пределы `area` (с запасом, чтобы не вытащить случайно). */
export function isDraggedOut(x: number, y: number, area: { left: number; top: number; right: number; bottom: number }): boolean {
  return x < area.left - DRAG_OUT || x > area.right + DRAG_OUT || y < area.top - DRAG_OUT || y > area.bottom + DRAG_OUT
}

/** Полоса у края, где список прокручивается сам, px. */
const EDGE = 56
/** Наибольшая скорость прокрутки, px/с: у самого края и за ним. */
const MAX_SPEED = 1200

/**
 * Скорость прокрутки у края, px/с: минус — к началу списка, 0 — указатель не у края.
 * `view` — видимая часть списка. Растёт плавно, чтобы у границы полосы не было рывка.
 */
export function edgeSpeed(pointer: number, view: Span): number {
  // В маленьком окне середина всегда остаётся спокойной.
  const edge = Math.min(EDGE, view.size / 3)
  const speed = (depth: number) => MAX_SPEED * Math.min(1, depth / edge) ** 2
  const before = view.start + edge - pointer
  if (before > 0) return -speed(before)
  const after = pointer - (view.start + view.size - edge)
  return after > 0 ? speed(after) : 0
}

export const sortable: Action<HTMLElement, SortableOptions> = (node, initial) => {
  let opts = initial
  let start: { x: number; y: number; pointerId: number; item: HTMLElement } | null = null
  let drag: {
    el: HTMLElement
    items: HTMLElement[]
    spans: Span[]
    /** Где был сам список: при прокрутке он уезжает вместе с местами из spans. */
    origin: number
    /** Что прокручивать у края; null — список помещается целиком. */
    scroller: HTMLElement | null
    index: number
    target: number
    /** Элемент вытащили за пределы списка. */
    out: boolean
  } | null = null
  let suppressClick = false
  /** Последнее положение указателя вдоль оси: нужно, когда список прокрутили, не двигая мышь. */
  let pointer = 0
  /** Кадр прокрутки у края: не 0, только пока список прокручивается. */
  let frame = 0

  const pos = (e: PointerEvent) => (opts.axis === 'x' ? e.clientX : e.clientY)
  const spanOf = (el: Element): Span => {
    const r = el.getBoundingClientRect()
    return opts.axis === 'x' ? { start: r.left, size: r.width } : { start: r.top, size: r.height }
  }
  const translate = (v: number) => (opts.axis === 'x' ? `translateX(${v}px)` : `translateY(${v}px)`)

  /** Элементы этого списка (вложенные sortable-списки не трогаем). */
  const ownItems = () =>
    [...node.querySelectorAll<HTMLElement>('[data-sort-id]')].filter(
      (el) => el.parentElement?.closest('[data-sortable]') === node,
    )

  function onPointerDown(e: PointerEvent) {
    suppressClick = false
    if (opts.disabled || e.button !== 0) return
    const target = e.target as HTMLElement
    if (target.closest('button, input, a, [data-no-drag]')) return
    const item = target.closest<HTMLElement>('[data-sort-id]')
    if (!item || !ownItems().includes(item)) return
    start = { x: e.clientX, y: e.clientY, pointerId: e.pointerId, item }
    window.addEventListener('pointermove', onPointerMove)
    window.addEventListener('pointerup', onPointerUp)
    window.addEventListener('pointercancel', cancel)
  }

  function begin(item: HTMLElement) {
    const items = ownItems()
    const index = items.indexOf(item)
    drag = { el: item, items, spans: items.map(spanOf), origin: spanOf(node).start, scroller: findScroller(), index, target: index, out: false }
    node.classList.add('sorting')
    item.classList.add('dragging')
    window.addEventListener('keydown', onKey)
    window.addEventListener('scroll', follow, true)
  }

  function onPointerMove(e: PointerEvent) {
    if (!start || e.pointerId !== start.pointerId) return
    if (!drag) {
      const moved = Math.hypot(e.clientX - start.x, e.clientY - start.y)
      if (moved < THRESHOLD) return
      if (!ownItems().includes(start.item)) return reset()
      begin(start.item)
    }
    pointer = pos(e)
    setOut(isOut(e))
    follow()
    if (!frame && scrollSpeed()) startScroll()
  }

  function isOut(e: PointerEvent): boolean {
    const area = opts.ondragout && node.closest(opts.outside ?? '[data-sortable]')
    return !!area && isDraggedOut(e.clientX, e.clientY, area.getBoundingClientRect())
  }

  function setOut(out: boolean) {
    if (!drag || drag.out === out) return
    drag.out = out
    drag.el.classList.toggle('dragged-out', out)
  }

  /** Ближайший предок, который прокручивается вдоль оси. */
  function findScroller(): HTMLElement | null {
    for (let el: HTMLElement | null = node; el; el = el.parentElement) {
      const style = getComputedStyle(el)
      const x = opts.axis === 'x'
      if (!/auto|scroll/.test(x ? style.overflowX : style.overflowY)) continue
      if (x ? el.scrollWidth > el.clientWidth : el.scrollHeight > el.clientHeight) return el
    }
    return null
  }

  /** Скорость прокрутки сейчас; 0 — не у края или в ту сторону элементов больше нет. */
  function scrollSpeed(): number {
    if (!start || !drag?.scroller || drag.out) return 0
    const view = spanOf(drag.scroller)
    const speed = edgeSpeed(pointer, view)
    // Взяли вкладку, которая уже была у края, и ведут от него: прокрутка только помешает.
    const moved = pointer - (opts.axis === 'x' ? start.x : start.y)
    if (speed * moved <= 0) return 0
    // Края считаем по элементам: рамка самого списка бывает уже них (полоса вкладок).
    const shift = spanOf(node).start - drag.origin
    const last = drag.spans[drag.spans.length - 1]
    const hidden =
      speed < 0
        ? view.start - (drag.spans[0].start + shift)
        : last.start + last.size + shift - (view.start + view.size)
    return hidden >= 1 ? speed : 0
  }

  function startScroll() {
    let last = performance.now()
    // Доли пикселя копим: иначе медленная прокрутка на 120 Гц стояла бы на месте.
    let rest = 0
    const step = (now: number) => {
      frame = 0
      const speed = scrollSpeed()
      const el = drag?.scroller
      if (!speed || !el) return
      // После паузы (фоновое окно) не прыгаем через весь список.
      rest += (speed * Math.min(50, Math.max(0, now - last))) / 1000
      last = now
      const whole = Math.trunc(rest)
      rest -= whole
      if (whole) {
        const side = opts.axis === 'x' ? 'scrollLeft' : 'scrollTop'
        const was = el[side]
        el[side] += whole
        if (el[side] === was) return
        follow()
      }
      frame = requestAnimationFrame(step)
    }
    frame = requestAnimationFrame(step)
  }

  /** Ставит элемент под указатель и раздвигает соседей. */
  function follow() {
    if (!start || !drag) return
    const d = drag
    const scrolled = d.origin - spanOf(node).start
    // Вытащенный элемент возвращается на место: оттуда его и заберут.
    const moved = d.out ? 0 : pointer - (opts.axis === 'x' ? start.x : start.y) + scrolled
    const { delta, target } = dragTo(d.spans, d.index, moved)
    d.el.style.transform = translate(delta)
    if (target === d.target) return
    d.target = target
    // Соседи между старым и новым местом сдвигаются на размер перетаскиваемого (с учётом зазора).
    const [a, b] = d.spans
    const gap = b ? b.start - (a.start + a.size) : 0
    const step = d.spans[d.index].size + gap
    d.items.forEach((el, i) => {
      if (i === d.index) return
      let shift = 0
      if (i > d.index && i <= target) shift = -step
      if (i < d.index && i >= target) shift = step
      el.style.transform = shift ? translate(shift) : ''
    })
  }

  async function onPointerUp(e: PointerEvent) {
    if (!start || e.pointerId !== start.pointerId) return
    const d = drag
    if (d?.out) {
      const id = d.el.dataset.sortId!
      cancel()
      opts.ondragout?.(id, e.clientX, e.clientY)
      return
    }
    reset()
    if (!d) return
    suppressClick = true
    const ids = d.items.map((el) => el.dataset.sortId!)
    const [moved] = ids.splice(d.index, 1)
    ids.splice(d.target, 0, moved)
    // FLIP: запоминаем, где элементы видны сейчас, сбрасываем сдвиги и анимируем к новым местам.
    const before = snapshot(node)
    clearTransforms(d.items)
    if (d.target !== d.index) {
      opts.onreorder(ids)
      await tick()
    }
    playFlip(node, before)
  }

  function cancel() {
    const d = drag
    reset()
    if (!d) return
    const before = snapshot(node)
    clearTransforms(d.items)
    playFlip(node, before)
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === 'Escape') cancel()
  }

  function clearTransforms(items: HTMLElement[]) {
    node.classList.add('sort-settling')
    for (const el of items) el.style.transform = ''
    node.offsetWidth // применить без transition
    node.classList.remove('sort-settling')
  }

  function reset() {
    start = null
    cancelAnimationFrame(frame)
    frame = 0
    window.removeEventListener('pointermove', onPointerMove)
    window.removeEventListener('pointerup', onPointerUp)
    window.removeEventListener('pointercancel', cancel)
    window.removeEventListener('keydown', onKey)
    window.removeEventListener('scroll', follow, true)
    if (drag) {
      drag.el.classList.remove('dragging', 'dragged-out')
      node.classList.remove('sorting')
    }
    drag = null
  }

  // Клик после перетаскивания не должен выбирать вкладку.
  function onClickCapture(e: MouseEvent) {
    if (!suppressClick) return
    suppressClick = false
    e.stopPropagation()
    e.preventDefault()
  }

  node.dataset.sortable = ''
  node.addEventListener('pointerdown', onPointerDown)
  node.addEventListener('click', onClickCapture, true)

  return {
    update(next) {
      opts = next
    },
    destroy() {
      reset()
      node.removeEventListener('pointerdown', onPointerDown)
      node.removeEventListener('click', onClickCapture, true)
    },
  }
}
