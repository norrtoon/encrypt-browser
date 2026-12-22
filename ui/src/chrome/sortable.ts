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
 */
import { tick } from 'svelte'
import type { Action } from 'svelte/action'
import { playFlip, snapshot } from './motion'

export interface SortableOptions {
  axis: 'x' | 'y'
  onreorder: (ids: string[]) => void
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

export const sortable: Action<HTMLElement, SortableOptions> = (node, initial) => {
  let opts = initial
  let start: { x: number; y: number; pointerId: number; item: HTMLElement } | null = null
  let drag: {
    el: HTMLElement
    items: HTMLElement[]
    spans: Span[]
    /** Где был сам список: при прокрутке он уезжает вместе с местами из spans. */
    origin: number
    index: number
    target: number
  } | null = null
  let suppressClick = false
  /** Последнее положение указателя вдоль оси: нужно, когда список прокрутили, не двигая мышь. */
  let pointer = 0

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
    drag = { el: item, items, spans: items.map(spanOf), origin: spanOf(node).start, index, target: index }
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
    follow()
  }

  /** Ставит элемент под указатель и раздвигает соседей. */
  function follow() {
    if (!start || !drag) return
    const d = drag
    const scrolled = d.origin - spanOf(node).start
    const { delta, target } = dragTo(d.spans, d.index, pointer - (opts.axis === 'x' ? start.x : start.y) + scrolled)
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
    window.removeEventListener('pointermove', onPointerMove)
    window.removeEventListener('pointerup', onPointerUp)
    window.removeEventListener('pointercancel', cancel)
    window.removeEventListener('keydown', onKey)
    window.removeEventListener('scroll', follow, true)
    if (drag) {
      drag.el.classList.remove('dragging')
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
