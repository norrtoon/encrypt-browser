/**
 * Закрытие выпадающих меню: клик вне элемента или Esc (Svelte action).
 * Слушатели висят только пока меню открыто — action ставят на открытое меню.
 */
import type { Action } from 'svelte/action'

export const dismiss: Action<HTMLElement, () => void> = (node, onclose) => {
  let close = onclose
  const onPointer = (e: PointerEvent) => {
    if (!node.contains(e.target as Node)) close()
  }
  const onKey = (e: KeyboardEvent) => {
    if (e.key === 'Escape') {
      e.stopPropagation()
      close()
    }
  }
  // Откладываем подписку, чтобы клик, открывший меню, его не закрыл.
  queueMicrotask(() => document.addEventListener('pointerdown', onPointer, true))
  document.addEventListener('keydown', onKey, true)
  return {
    update(next) {
      close = next
    },
    destroy() {
      document.removeEventListener('pointerdown', onPointer, true)
      document.removeEventListener('keydown', onKey, true)
    },
  }
}
