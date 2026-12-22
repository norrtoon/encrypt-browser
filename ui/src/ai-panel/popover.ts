/**
 * Выпадающий список панели (Svelte action): клик мимо или Esc закрывает, ↑/↓ ходят по
 * элементам [data-item], фокус возвращается на кнопку. Слушатели живут, пока список открыт.
 */
import type { Action } from 'svelte/action'

export const popover: Action<HTMLElement, { trigger: HTMLElement | undefined; onclose: () => void }> = (node, options) => {
  let current = options
  const items = () => [...node.querySelectorAll<HTMLElement>('[data-item]')]

  const onPointer = (e: PointerEvent) => {
    const target = e.target as Node
    // Кнопка сама закроет список своим кликом.
    if (!node.contains(target) && !current.trigger?.contains(target)) current.onclose()
  }
  const onKey = (e: KeyboardEvent) => {
    if (e.key === 'Escape') {
      e.stopPropagation()
      e.preventDefault()
      current.trigger?.focus()
      current.onclose()
    } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      const all = items()
      if (!all.length || !node.contains(document.activeElement)) return
      const at = all.indexOf(document.activeElement as HTMLElement)
      const step = e.key === 'ArrowDown' ? 1 : -1
      all[at === -1 ? 0 : (at + step + all.length) % all.length].focus()
      e.preventDefault()
    }
  }
  document.addEventListener('pointerdown', onPointer, true)
  document.addEventListener('keydown', onKey, true)
  const all = items()
  ;(all.find((el) => el.getAttribute('aria-current') === 'true') ?? all[0] ?? node.querySelector('button'))?.focus()

  return {
    update(next) {
      current = next
    },
    destroy() {
      document.removeEventListener('pointerdown', onPointer, true)
      document.removeEventListener('keydown', onKey, true)
    },
  }
}
