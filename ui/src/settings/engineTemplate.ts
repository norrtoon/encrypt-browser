/**
 * Проверка своего поисковика в форме. Повторяет `CustomEngine::new` из crate `search`,
 * чтобы сразу показать ошибку; окончательно проверяет ядро. Совпадение случаев и текстов
 * сверяет settings.test.ts по исходникам crate.
 */

export type TemplateError =
  | 'EmptyName'
  | 'InvalidUrl'
  | 'InsecureScheme'
  | 'MissingPlaceholder'
  | 'MultiplePlaceholders'
  | 'PlaceholderInHost'
  | 'Credentials'

export const ERROR_TEXT: Record<TemplateError, string> = {
  EmptyName: 'укажите название поисковика',
  InvalidUrl: 'это не адрес: нужен вид https://example.org/search?q=%s',
  InsecureScheme: 'адрес должен начинаться с https:// (http:// — только для localhost)',
  MissingPlaceholder: 'в адресе нет %s — места, куда подставить запрос',
  MultiplePlaceholders: '%s должен встречаться в адресе один раз',
  PlaceholderInHost: '%s должен стоять после домена: в пути или параметрах',
  Credentials: 'в адресе не должно быть логина и пароля',
}

/** Текст ошибки для формы: с заглавной буквы. */
export function errorText(error: TemplateError): string {
  const text = ERROR_TEXT[error]
  return text[0].toUpperCase() + text.slice(1)
}

export function validateEngine(name: string, template: string): TemplateError | null {
  return name.trim() ? validateTemplate(template.trim()) : 'EmptyName'
}

export function validateTemplate(template: string): TemplateError | null {
  // Парсер URL молча выбрасывает переводы строк и лишние слэши: иначе %s мог бы стать доменом.
  if (/[\p{White_Space}\p{Cc}]/u.test(template)) return 'InvalidUrl'
  const split = template.indexOf('://')
  if (split < 0) return 'InvalidUrl'
  const scheme = template.slice(0, split).toLowerCase()
  if (scheme !== 'https' && scheme !== 'http') return 'InsecureScheme'
  const authority = template.slice(split + 3).split(/[/\\?#]/)[0]
  if (!authority) return 'InvalidUrl'
  const count = template.split('%s').length - 1
  if (count !== 1) return count ? 'MultiplePlaceholders' : 'MissingPlaceholder'
  if (authority.includes('%s')) return 'PlaceholderInHost'
  let url: URL
  try {
    url = new URL(template.replace('%s', 'query'))
  } catch {
    return 'InvalidUrl'
  }
  // Сначала схема: http://localhost@evil.com — прежде всего не https.
  if (url.username || url.password) return scheme === 'https' ? 'Credentials' : 'InsecureScheme'
  if (scheme === 'http' && !/^(localhost|127(\.\d+){3}|\[::1\])$/.test(url.hostname)) return 'InsecureScheme'
  return null
}

/** Адрес для примера в форме: запрос не кодируем, его читает человек. */
export function exampleUrl(template: string, query: string): string {
  return template.trim().replace('%s', () => query)
}

/** Домен поисковика для подписи в списке. */
export function engineHost(template: string): string {
  try {
    return new URL(template.replace('%s', 'query')).host.replace(/^www\./, '')
  } catch {
    return template
  }
}
