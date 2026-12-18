/**
 * Что делать с текстом из поля поиска: открыть адрес или искать.
 *
 * Адресом считается:
 *  - текст со схемой из разрешённого списка (https://…, http://…, encrypt://…, about:…, file://…);
 *  - домен вида example.org, sub.example.co.uk/path, localhost[:порт], IPv4[:порт].
 * Всё остальное (в том числе javascript: и data:) — поисковый запрос.
 */

export type Resolved = { kind: 'url'; url: string } | { kind: 'search'; query: string }

/** Схемы, которые со страницы новой вкладки можно открыть как адрес. */
const ALLOWED_SCHEMES = new Set(['http:', 'https:', 'encrypt:', 'about:', 'file:'])

const SCHEME_RE = /^([a-z][a-z\d+.-]*):/i
/** Последняя часть домена — буквы (TLD) или xn-- (IDN), не короче двух символов. */
const DOMAIN_RE = /^(?:[\p{L}\p{N}](?:[\p{L}\p{N}-]*[\p{L}\p{N}])?\.)+(?:\p{L}{2,}|xn--[a-z\d-]+)\.?$/iu
const IPV4_RE = /^(?:(?:25[0-5]|2[0-4]\d|1?\d?\d)\.){3}(?:25[0-5]|2[0-4]\d|1?\d?\d)$/

function looksLikeHost(text: string): boolean {
  // Отделяем путь, запрос, якорь и порт.
  const hostPort = text.split(/[/?#]/, 1)[0]
  const match = /^(.*?)(?::(\d{1,5}))?$/.exec(hostPort)
  if (!match) return false
  const [, host, port] = match
  if (port !== undefined && Number(port) > 65535) return false
  const lower = host.toLowerCase()
  return lower === 'localhost' || IPV4_RE.test(lower) || DOMAIN_RE.test(lower)
}

export function resolveInput(input: string): Resolved | null {
  const text = input.trim()
  if (!text) return null
  if (/\s/.test(text)) return { kind: 'search', query: text }

  // Сначала домен: «localhost:5173» — адрес, а не схема «localhost:».
  if (looksLikeHost(text)) {
    try {
      return { kind: 'url', url: new URL(`https://${text}`).href }
    } catch {
      return { kind: 'search', query: text }
    }
  }

  const scheme = SCHEME_RE.exec(text)?.[1]
  if (scheme && ALLOWED_SCHEMES.has(`${scheme.toLowerCase()}:`)) {
    try {
      const url = new URL(text)
      // «https:foo» без хоста — не адрес.
      if ((url.protocol === 'http:' || url.protocol === 'https:') && !url.hostname) throw new Error()
      return { kind: 'url', url: url.href }
    } catch {
      /* не адрес — ищем */
    }
  }
  return { kind: 'search', query: text }
}
