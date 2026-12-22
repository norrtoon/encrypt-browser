/** Провайдеры и проверка формы подключения модели. */
import type { ModelDraft, ModelInfo, ProviderKind } from './types'

export const PROVIDERS: readonly { kind: ProviderKind; name: string; hint: string }[] = [
  { kind: 'anthropic', name: 'Anthropic', hint: 'claude-…' },
  { kind: 'openai', name: 'OpenAI', hint: 'gpt-…' },
  { kind: 'compatible', name: 'Другой', hint: 'название модели' },
]

/** Готовые адреса OpenAI-совместимых серверов. */
export const PRESETS: readonly { name: string; baseUrl: string }[] = [
  { name: 'Ollama', baseUrl: 'http://localhost:11434/v1' },
  { name: 'LM Studio', baseUrl: 'http://localhost:1234/v1' },
  { name: 'OpenRouter', baseUrl: 'https://openrouter.ai/api/v1' },
  { name: 'Groq', baseUrl: 'https://api.groq.com/openai/v1' },
  { name: 'DeepSeek', baseUrl: 'https://api.deepseek.com/v1' },
]

function parse(url: string | null): URL | null {
  try {
    return url ? new URL(url.trim()) : null
  } catch {
    return null
  }
}

function isLoopback(url: URL): boolean {
  return /^(localhost|127(\.\d+){3}|\[::1\])$/.test(url.hostname)
}

/** Модель работает на этом Mac: данные страницы никуда не уходят. */
export function isLocal(model: Pick<ModelInfo, 'kind' | 'baseUrl'>): boolean {
  const url = model.kind === 'compatible' ? parse(model.baseUrl) : null
  return url !== null && isLoopback(url)
}

/** Куда уходят запросы: название провайдера или адрес сервера. */
export function sourceName(model: Pick<ModelInfo, 'kind' | 'baseUrl'>): string {
  if (model.kind !== 'compatible') return PROVIDERS.find((p) => p.kind === model.kind)!.name
  const url = parse(model.baseUrl)
  if (!url) return 'Свой сервер'
  const preset = PRESETS.find((p) => new URL(p.baseUrl).host === url.host)
  return preset?.name ?? url.host
}

export function emptyDraft(): ModelDraft {
  return { id: null, name: '', kind: 'anthropic', model: '', baseUrl: '', apiKey: '' }
}

export function draftOf(model: ModelInfo): ModelDraft {
  const { id, name, kind, baseUrl } = model
  return { id, name, kind, model: model.model, baseUrl: baseUrl ?? '', apiKey: '' }
}

export type DraftErrors = Partial<Record<'baseUrl' | 'apiKey' | 'model', string>>

/**
 * `saved` — модель, которую меняют. Её ключ можно не вводить заново, только пока запросы
 * идут туда же: иначе сохранённый ключ ушёл бы на чужой сервер.
 */
export function validateDraft(draft: ModelDraft, saved: ModelInfo | null = null): DraftErrors {
  const errors: DraftErrors = {}
  const key = draft.apiKey.trim()
  if (!draft.model.trim()) errors.model = 'Укажите модель'

  const sameTarget =
    saved !== null &&
    saved.kind === draft.kind &&
    (draft.kind !== 'compatible' || parse(saved.baseUrl)?.origin === parse(draft.baseUrl)?.origin)
  const keepsKey = saved?.hasKey === true && !key

  if (draft.kind === 'compatible') {
    const url = parse(draft.baseUrl)
    if (!url || (url.protocol !== 'https:' && url.protocol !== 'http:')) {
      errors.baseUrl = 'Введите адрес, например http://localhost:11434/v1'
    } else if (url.username || url.password) {
      errors.baseUrl = 'Уберите логин и пароль из адреса'
    } else if (url.protocol === 'http:' && !isLoopback(url) && (key || keepsKey)) {
      errors.baseUrl = 'По http:// ключ ушёл бы без шифрования. Нужен адрес https://'
    } else if (keepsKey && !sameTarget) {
      errors.apiKey = 'Адрес изменился, введите ключ для него'
    }
  } else if (!key && !(keepsKey && sameTarget)) {
    errors.apiKey = 'Введите ключ API'
  }
  return errors
}
