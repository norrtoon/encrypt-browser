/** Разрешения сайтов. Спрашивает и хранит ответы ядро. */
import type { IconName } from '../chrome/icons'

export type PermissionKind = 'camera' | 'microphone' | 'location' | 'notifications'

/** Запрос сайта, который ждёт ответа. */
export interface PermissionRequest {
  id: string
  /** Домен страницы в адресной строке. Его ставит ядро; имени, которым назвался сам сайт, тут нет. */
  host: string
  /** Камеру и микрофон сайт может попросить вместе. */
  kinds: PermissionKind[]
}

/** `once` — пока вкладка открыта на этом сайте; ничего не запоминается. */
export type PermissionDecision = 'allow' | 'once' | 'deny'

export type PermissionValue = 'ask' | 'allow' | 'deny'

/** Сохранённые ответы одного сайта. */
export interface SitePermissions {
  host: string
  values: Partial<Record<PermissionKind, PermissionValue>>
}

export const PERMISSIONS: readonly { kind: PermissionKind; name: string; icon: IconName }[] = [
  { kind: 'camera', name: 'Камера', icon: 'camera' },
  { kind: 'microphone', name: 'Микрофон', icon: 'mic' },
  { kind: 'location', name: 'Геопозиция', icon: 'place' },
  { kind: 'notifications', name: 'Уведомления', icon: 'bell' },
]

export const iconOf = (kind: PermissionKind): IconName => PERMISSIONS.find((p) => p.kind === kind)!.icon

/** Что просит сайт: продолжение фразы после домена. */
export function requestText(kinds: readonly PermissionKind[]): string {
  if (kinds.includes('camera') && kinds.includes('microphone')) return 'просит камеру и микрофон'
  switch (kinds[0]) {
    case 'camera':
      return 'просит камеру'
    case 'microphone':
      return 'просит микрофон'
    case 'location':
      return 'хочет знать, где вы'
    default:
      return 'хочет присылать уведомления'
  }
}

/** Уведомления приходят, когда вкладка уже закрыта: «только сейчас» для них ничего не значит. */
export function decisionsFor(kinds: readonly PermissionKind[]): readonly PermissionDecision[] {
  return kinds.includes('notifications') ? ['deny', 'allow'] : ['deny', 'once', 'allow']
}
