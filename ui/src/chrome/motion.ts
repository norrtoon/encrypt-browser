/**
 * Движение списков вкладок по «бюджету красоты»: только transform и opacity,
 * длительности и кривая — из токенов темы (--duration, --ease). При
 * «Уменьшить движение» токены равны 0, и анимации просто не запускаются.
 * Всё работает через Web Animations API и завершается само: в покое ничего не крутится.
 */
import { tick } from 'svelte'

/** Длительность токена в миллисекундах (0 при reduced-motion). */
export function durationMs(el: Element, token = '--duration'): number {
  const raw = getComputedStyle(el).getPropertyValue(token).trim()
  const n = Number.parseFloat(raw)
  if (!Number.isFinite(n)) return 0
  return raw.endsWith('ms') ? n : n * 1000
}

export function easing(el: Element): string {
  return getComputedStyle(el).getPropertyValue('--ease').trim() || 'ease-out'
}

export type Snapshot = Map<string, DOMRect>

/** Запоминает положение элементов с data-flip-id внутри контейнера (до изменения DOM). */
export function snapshot(container: Element): Snapshot {
  const map: Snapshot = new Map()
  for (const el of container.querySelectorAll<HTMLElement>('[data-flip-id]')) {
    map.set(el.dataset.flipId!, el.getBoundingClientRect())
  }
  return map
}

/**
 * FLIP: после изменения DOM плавно переводит элементы из старых положений в новые.
 * Двигается только transform, раскладка не пересчитывается в каждом кадре.
 */
export function playFlip(container: Element, before: Snapshot) {
  const duration = durationMs(container)
  if (!duration) return
  const ease = easing(container)
  for (const el of container.querySelectorAll<HTMLElement>('[data-flip-id]')) {
    const was = before.get(el.dataset.flipId!)
    if (!was) continue
    const now = el.getBoundingClientRect()
    const dx = was.left - now.left
    const dy = was.top - now.top
    if (Math.abs(dx) < 0.5 && Math.abs(dy) < 0.5) continue
    el.animate([{ transform: `translate(${dx}px, ${dy}px)` }, { transform: 'none' }], { duration, easing: ease })
  }
}

/**
 * «Призрак» закрываемого элемента: копия на его месте, которая гаснет и чуть
 * уменьшается, пока соседи съезжают на освободившееся место.
 * Контейнер должен быть position: relative. Промис — когда копии уже нет.
 */
export async function ghostOut(el: HTMLElement, container: HTMLElement): Promise<void> {
  const duration = durationMs(container, '--duration-fast')
  // Закрытое другими окно не рисуется, и анимация в нём не закончилась бы.
  if (!duration || document.hidden) return
  const box = el.getBoundingClientRect()
  const host = container.getBoundingClientRect()
  const ghost = el.cloneNode(true) as HTMLElement
  ghost.removeAttribute('data-flip-id')
  ghost.removeAttribute('data-sort-id')
  ghost.removeAttribute('id')
  ghost.setAttribute('aria-hidden', 'true')
  ghost.inert = true
  Object.assign(ghost.style, {
    position: 'absolute',
    left: `${box.left - host.left + container.scrollLeft}px`,
    top: `${box.top - host.top + container.scrollTop}px`,
    width: `${box.width}px`,
    height: `${box.height}px`,
    margin: '0',
    pointerEvents: 'none',
  })
  container.append(ghost)
  const animation = ghost.animate(
    [{ opacity: 1, transform: 'none' }, { opacity: 0, transform: 'scale(0.92)' }],
    { duration, easing: easing(container), fill: 'forwards' },
  )
  await animation.finished.catch(() => {})
  ghost.remove()
}

/** Изменить список и плавно перевести соседей на новые места (FLIP). */
export async function withFlip(container: Element | null | undefined, change: () => void) {
  if (!container) return change()
  const before = snapshot(container)
  change()
  await tick()
  playFlip(container, before)
}
