/** Загрузки. Файл скачивает и проверяет ядро, интерфейс показывает состояние. */

export type DownloadState = 'running' | 'paused' | 'done' | 'failed' | 'cancelled' | 'dangerous'

/** Почему не скачалось. */
export type DownloadError = 'network' | 'server' | 'disk' | 'access' | 'missing'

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
