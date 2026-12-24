/**
 * Данные и действия панели ИИ. Компоненты не владеют состоянием: на этапе 4 данные придут
 * событиями ядра, а каждое действие станет командой. Сейчас их обслуживает preview/.
 */

export type ProviderKind = 'anthropic' | 'openai' | 'compatible'

export interface ModelInfo {
  id: string
  /** Название в интерфейсе. */
  name: string
  kind: ProviderKind
  /** Идентификатор модели у провайдера. */
  model: string
  /** Только для OpenAI-совместимых. */
  baseUrl: string | null
  /** Есть ли ключ в Связке ключей. Сам ключ интерфейс никогда не получает. */
  hasKey: boolean
}

/** Заполненная форма модели. Ключ живёт только до сохранения. */
export interface ModelDraft {
  id: string | null
  name: string
  kind: ProviderKind
  model: string
  baseUrl: string
  /** Пустая строка: оставить сохранённый ключ или работать без ключа. */
  apiKey: string
}

export type TestResult = { ok: true; models: string[] } | { ok: false; message: string }

export type StepState = 'running' | 'done' | 'error' | 'cancelled'

export interface Step {
  id: string
  label: string
  /** Подробность: адрес, название кнопки, причина ошибки. */
  detail?: string
  state: StepState
}

interface RequestBase {
  id: string
  /** Страница, на которой действует ИИ. Адрес ставит ядро, а не модель. */
  pageUrl: string
  /** Пояснение модели. Недоверенный текст: показывается отдельно от фактов. */
  reason?: string
}

export type ConfirmRequest = RequestBase &
  (
    | { kind: 'form'; targetUrl: string; button: string; fields: { name: string; value: string }[] }
    | { kind: 'purchase'; items: { name: string; price: string }[]; total: string; payment: string }
    | { kind: 'navigate'; targetUrl: string }
    | { kind: 'script'; code: string }
  )

export type ConfirmKind = ConfirmRequest['kind']
export type Decision = 'once' | 'site' | 'deny'
export type ConfirmState = 'pending' | 'once' | 'site' | 'denied' | 'cancelled'

/** Виды ошибок `ErrorKind` из crates/ai-providers/src/error.rs, с маленькой буквы. */
export type ErrorKind =
  | 'address'
  | 'auth'
  | 'forbidden'
  | 'billing'
  | 'rateLimited'
  | 'modelNotFound'
  | 'contextTooLong'
  | 'refused'
  | 'unavailable'
  | 'interrupted'
  | 'invalidToolCall'
  | 'rejected'
  | 'invalidRequest'
  | 'protocol'

export interface ChatError {
  kind: ErrorKind
  /** Для лимита: время сброса («14:32»). Без обратного отсчёта, чтобы не держать таймер. */
  resetAt?: string
  /** Подробность от сервера, на английском. Недоверенный текст. */
  detail?: string
}

export type Part =
  | { type: 'text'; text: string }
  /** Ход размышлений. Текст бывает пустым: не все провайдеры его отдают. */
  | { type: 'thinking'; text: string }
  | { type: 'steps'; steps: Step[] }
  | { type: 'confirm'; request: ConfirmRequest; state: ConfirmState }

export interface UserMessage {
  id: string
  role: 'user'
  text: string
}

export interface AssistantMessage {
  id: string
  role: 'assistant'
  parts: Part[]
  status: 'streaming' | 'done' | 'stopped' | 'error'
  error?: ChatError
}

export type Message = UserMessage | AssistantMessage

/** Чем занят ИИ: ничем, пишет ответ, управляет вкладкой, ждёт решения пользователя. */
export type RunState = 'idle' | 'answering' | 'acting' | 'confirming'

export interface TabContext {
  title: string
  url: string
  enabled: boolean
}

export interface ChatSummary {
  id: string
  title: string
  date: string
}

export interface Suggestion {
  label: string
  prompt: string
  /** false: подставить в поле и дать дописать. */
  send: boolean
}

export interface AiActions {
  onclose: () => void
  onsend: (text: string) => void
  onstop: () => void
  onretry: (messageId: string) => void
  oncopy: (text: string) => Promise<void>
  /** Открыть ссылку из ответа во вкладке. Приходят только http(s)-адреса. */
  onlink: (url: string) => void
  ondecide: (requestId: string, decision: Decision) => void
  oncontext: (enabled: boolean) => void
  onnewchat: () => void
  onopenchat: (id: string) => void
  ondeletechat: (id: string) => void
  onselectmodel: (id: string) => void
  ontestmodel: (draft: ModelDraft) => Promise<TestResult>
  onsavemodel: (draft: ModelDraft) => void
  ondeletemodel: (id: string) => void
}
