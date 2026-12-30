/**
 * Мост страницы настроек к ядру. Типы повторяют crates/ipc/src/settings.rs: при изменении
 * меняйте оба места.
 *
 * Мост отдельный от интерфейса (`chrome/ipc.ts`): управлять вкладками и навигацией
 * отсюда нельзя. Он есть только у страницы `encrypt://settings` (docs/ipc.md).
 */
import type { PermissionKind, PermissionValue, SitePermissions } from '../permissions/types'
import type { SectionId } from './sections'
import type { EngineDraft, SettingsActions, SettingsValues } from './types'

/** Настройки, которые хранит ядро. Чего браузер ещё не умеет, того здесь нет. */
export type StoredValues = Pick<
  SettingsValues,
  'networkSuggestions' | 'engine' | 'customEngines' | 'mode' | 'palette' | 'customAccent' | 'siteTint' | 'wallpaper' | 'showSites'
>

export type SettingsCommand =
  | { type: 'SetPermission'; host: string; kind: PermissionKind; value: PermissionValue }
  | { type: 'ForgetSite'; host: string }
  | { type: 'Change'; patch: Partial<Omit<StoredValues, 'customEngines'>> }
  | { type: 'PreviewAccent'; color: string }
  | { type: 'SaveEngine'; request: number; id: string | null; name: string; template: string }
  | { type: 'DeleteEngine'; id: string }
  | { type: 'Reset' }

export type SettingsEvent =
  | { type: 'Sites'; sites: Record<string, SitePermissions['values']> }
  | { type: 'Values'; values: StoredValues }
  | { type: 'EngineSaved'; request: number; error: string | null }
  | { type: 'OpenSection'; section: SectionId }

declare global {
  interface Window {
    encryptSettings?: { send(json: string): void }
    __encryptSettings?: (event: SettingsEvent) => void
  }
}

/** Действия экрана → команды ядра. `receive` передаёт сюда события ядра. */
export function createBridge(send: (command: SettingsCommand) => void) {
  const waiting = new Map<number, (error: string | null) => void>()
  let request = 0

  const actions: Omit<SettingsActions, 'onpickwallpaper'> = {
    onpermission: (host, kind, value) => send({ type: 'SetPermission', host, kind, value }),
    onforgetsite: host => send({ type: 'ForgetSite', host }),
    onchange: ({ tabLayout, transparency, ...patch }) => {
      if (Object.keys(patch).length) send({ type: 'Change', patch })
    },
    onpreview: ({ customAccent }) => {
      if (customAccent) send({ type: 'PreviewAccent', color: customAccent })
    },
    onsaveengine: ({ id, name, template }: EngineDraft) =>
      new Promise((resolve) => {
        waiting.set(++request, resolve)
        send({ type: 'SaveEngine', request, id, name, template })
      }),
    ondeleteengine: (id) => send({ type: 'DeleteEngine', id }),
    onreset: () => send({ type: 'Reset' }),
  }

  function receive(event: SettingsEvent) {
    if (event.type !== 'EngineSaved') return
    waiting.get(event.request)?.(event.error)
    waiting.delete(event.request)
  }

  return { actions, receive }
}
