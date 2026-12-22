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

export const sortable: Action<HTMLElement, SortableOptions> = (node, initial) => {
  let opts = initial
  let start: { x: number; y: number; pointerId: number; item: HTMLElement } | null = null
  let drag: {
    el: HTMLElement
    items: HTMLElement[]
    rects: DOMRect[]
    index: number
    target: number
  } | null = null
  let suppressClick = false

  const pos = (e: PointerEvent) => (opts.axis === 'x' ? e.clientX : e.clientY)
  const startOf = (r: DOMRect) => (opts.axis === 'x' ? r.left : r.top)
  const sizeOf = (r: DOMRect) => (opts.axis === 'x' ? r.width : r.height)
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
    drag = { el: item, items, rects: items.map((el) => el.getBoundingClientRect()), index, target: index }
    node.classList.add('sorting')
    item.classList.add('dragging')
    window.addEventListener('keydown', onKey)
  }

  function onPointerMove(e: PointerEvent) {
    if (!start || e.pointerId !== start.pointerId) return
    if (!drag) {
      const moved = Math.hypot(e.clientX - start.x, e.clientY - start.y)
      if (moved < THRESHOLD) return
      if (!ownItems().includes(start.item)) return reset()
      begin(start.item)
    }
    const d = drag!
    const first = d.rects[0]
    const last = d.rects[d.rects.length - 1]
    const self = d.rects[d.index]
    // Не даём утащить за пределы списка.
    const min = startOf(first) - startOf(self)
    const max = startOf(last) + sizeOf(last) - (startOf(self) + sizeOf(self))
    const delta = Math.min(max, Math.max(min, pos(e) - (opts.axis === 'x' ? start.x : start.y)))
    d.el.style.transform = translate(delta)

    const center = startOf(self) + sizeOf(self) / 2 + delta
    let target = 0
    d.rects.forEach((r, i) => {
      if (i !== d.index && startOf(r) + sizeOf(r) / 2 < center) target++
    })
    if (target === d.target) return
    d.target = target
    // Соседи между старым и новым местом сдвигаются на размер перетаскиваемого (с учётом зазора).
    const gap = d.rects.length > 1 ? startOf(d.rects[1]) - (startOf(d.rects[0]) + sizeOf(d.rects[0])) : 0
    const step = sizeOf(self) + gap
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
