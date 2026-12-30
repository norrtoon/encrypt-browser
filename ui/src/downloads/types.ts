/** Загрузки. Файл скачивает и проверяет ядро, интерфейс показывает состояние. */

export type DownloadState = 'running' | 'paused' | 'done' | 'failed' | 'cancelled' | 'dangerous'

/** Почему не скачалось. */
export type DownloadError = 'network' | 'server' | 'disk' | 'access' | 'missing' | 'save'

export interface Download {
  id: string
  /** Имя файла. Его предлагает сайт, поэтому текст недоверенный. */
  name: string
  /** Сайт, с которого начали загрузку. */
  host: string
  received: number
  /** null — сервер не сообщил размер. */
  total: number | null
  /** Байт в секунду, сглаженная ядром. */
  speed: number | null
  state: DownloadState
  error?: DownloadError
  /** Готовый файл удалили или перенесли. */
  gone?: boolean
  retryable?: boolean
}

export interface DownloadActions {
  onpause: (id: string) => void
  onresume: (id: string) => void
  oncancel: (id: string) => void
  onretry: (id: string) => void
  /** Открыть готовый файл. */
  onopen: (id: string) => void
  /** Показать в Finder. */
  onreveal: (id: string) => void
  /** Решение по опасному файлу: оставить или удалить с диска. */
  onkeep: (id: string) => void
  ondiscard: (id: string) => void
  /** Убрать из списка, файл остаётся. */
  onforget: (id: string) => void
  /** Убрать все завершённые. */
  onclear: () => void
}

type Action = 'pause' | 'resume' | 'cancel' | 'retry' | 'keep' | 'discard' | 'open' | 'reveal' | 'forget' | 'clear'
export type DownloadCommand = { type: 'Download'; action: Action; id: string }
export type DownloadsEvent = { type: 'Downloads'; items: Download[] }

export function downloadActions(send: (command: DownloadCommand) => void): DownloadActions {
  const act = (action: Action) => (id: string) => send({ type: 'Download', action, id })
  return {
    onpause: act('pause'), onresume: act('resume'), oncancel: act('cancel'),
    onretry: act('retry'), onkeep: act('keep'), ondiscard: act('discard'),
    onopen: act('open'), onreveal: act('reveal'), onforget: act('forget'),
    onclear: () => act('clear')(''),
  }
}
