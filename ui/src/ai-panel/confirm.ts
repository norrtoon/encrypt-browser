/**
 * Правила подтверждений (SPEC §7). Чистая логика без интерфейса; те же правила ядро
 * обязано проверять у себя: панель только показывает вопрос и передаёт ответ.
 */
import type { ConfirmKind, ConfirmRequest, ConfirmState, Decision } from './types'

/** Покупку и произвольный код всегда подтверждают заново. */
const ONE_TIME: ReadonlySet<ConfirmKind> = new Set(['purchase', 'script'])

export function decisionsFor(request: ConfirmRequest): readonly Decision[] {
  // Форма, которая отправляет данные на другой сайт, тоже подтверждается каждый раз.
  const foreign = request.kind === 'form' && originOf(request.targetUrl) !== originOf(request.pageUrl)
  return ONE_TIME.has(request.kind) || foreign ? ['deny', 'once'] : ['deny', 'once', 'site']
}

/** Состояние карточки после ответа. Повторный или недопустимый ответ ничего не меняет. */
export function decide(request: ConfirmRequest, state: ConfirmState, decision: Decision): ConfirmState {
  if (state !== 'pending' || !decisionsFor(request).includes(decision)) return state
  return decision === 'deny' ? 'denied' : decision
}

/** Сайт, к которому относится «Разрешать на этом сайте»: для перехода — новый адрес. */
export function scopeOf(request: ConfirmRequest): string {
  return originOf(request.kind === 'navigate' ? request.targetUrl : request.pageUrl)
}

export function originOf(url: string): string {
  try {
    const { origin } = new URL(url)
    return origin === 'null' ? url : origin
  } catch {
    return url
  }
}

/** Выданные разрешения: точное совпадение вида действия и адреса, поддомены не считаются. */
export class Grants {
  #keys = new Set<string>()

  allow(request: ConfirmRequest) {
    if (decisionsFor(request).includes('site')) this.#keys.add(this.#key(request))
  }

  has(request: ConfirmRequest): boolean {
    return decisionsFor(request).includes('site') && this.#keys.has(this.#key(request))
  }

  #key(request: ConfirmRequest): string {
    return `${request.kind} ${scopeOf(request)}`
  }
}

/** Сколько карточка должна провисеть, прежде чем «Разрешить» заработает: защита от клика по инерции. */
export const ARM_DELAY = 600

export type Press = 'pointer' | 'enter' | 'space'

/**
 * Срабатывает ли кнопка «Разрешить…». Отклонить можно всегда.
 * Enter не подтверждает ничего, кроме перехода: его жмут по привычке, отправляя сообщение.
 * Для остального есть пробел или клик.
 */
export function canAllow(kind: ConfirmKind, press: Press, armed: boolean, repeat = false): boolean {
  if (!armed || repeat) return false
  return press !== 'enter' || kind === 'navigate'
}

/**
 * Делает видимыми невидимые символы: ими можно спрятать часть адреса или кода
 * либо развернуть текст задом наперёд.
 */
export function visibleText(text: string): string {
  return text.replace(
    // eslint-disable-next-line no-control-regex
    /[\u0000-\u0008\u000b-\u001f\u007f-\u009f\u00ad\u061c\u200b\u200e\u200f\u2028-\u202e\u2060-\u206f\ufeff]/g,
    (c) => `⟨U+${c.charCodeAt(0).toString(16).toUpperCase().padStart(4, '0')}⟩`,
  )
}
