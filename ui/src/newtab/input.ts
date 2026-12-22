/**
 * Что делать с текстом из поля поиска: открыть адрес, искать или отказать.
 *
 * Правила — те же, что у адресной строки (crate `search`, crates/search/src/input.rs):
 * моста к ядру у страницы нет, поэтому разбор повторён здесь. Совпадение проверяет общий
 * образец crates/search/tests/input_cases.json в тестах обеих сторон; правишь одно —
 * правь и второе.
 */

export type Resolved =
  | { kind: 'url'; url: string }
  | { kind: 'search'; query: string }
  /** Не открывается и не уходит поисковику: в тексте может быть путь или токен. */
  | { kind: 'unsupported' }

/** Схемы, которые узнаём и без `//`; `site:…` и `define:…` — обычные запросы. */
const UNSUPPORTED_SCHEMES = new Set([
  'about',
  'blob',
  'chrome',
  'chrome-extension',
  'data',
  'encrypt',
  'file',
  'filesystem',
  'http',
  'https',
  'jar',
  'javascript',
  'mailto',
  'sms',
  'tel',
  'vbscript',
  'view-source',
])

const EDGE_SPACE_RE = /^\p{White_Space}+|\p{White_Space}+$/gu
const SPACE_RE = /\p{White_Space}/u
const SCHEME_RE = /^([a-z][a-z\d+.-]*):(.*)$/is
/** Домен с точкой; последняя часть — от двух букв или xn-- (IDN). */
const DOMAIN_RE =
  /^(?:[\p{Alphabetic}\p{N}](?:[\p{Alphabetic}\p{N}-]*[\p{Alphabetic}\p{N}])?\.)+(?:\p{Alphabetic}{2,}|xn--(?:[\p{Alphabetic}\p{N}-]*[\p{Alphabetic}\p{N}]))\.?$/iu
const OCTET = '(?:25[0-5]|2[0-4]\\d|1\\d\\d|[1-9]?\\d)'
const IPV4_RE = new RegExp(`^${OCTET}(?:\\.${OCTET}){3}$`)
const IPV6_RE = /^\[[\da-f:.]+\]$/i
/** Открываются по http: своих сертификатов у них обычно нет. */
const LOCAL_HOSTS = new Set(['localhost', '127.0.0.1', '[::1]'])

function parseUrl(text: string): URL | null {
  try {
    return new URL(text)
  } catch {
    return null
  }
}

/** Хост в начале текста без схемы, до пути и порта; `null` — текст начинается не с хоста. */
function leadingHost(text: string): string | null {
  const authority = text.split(/[/?#]/, 1)[0]
  const [, host, port] = /^(\[[^\]]*\]|[^:]*)(?::(\d+))?$/.exec(authority) ?? []
  if (!host || (port !== undefined && Number(port) > 65535)) return null
  const lower = host.toLowerCase()
  const isHost =
    lower === 'localhost' ||
    IPV4_RE.test(host) ||
    DOMAIN_RE.test(host) ||
    (IPV6_RE.test(host) && parseUrl(`http://${host}`) !== null)
  return isHost ? lower : null
}

function webAddress(text: string): string | null {
  if (SPACE_RE.test(text)) return null
  if (/^about:blank$/i.test(text)) return 'about:blank'
  const host = leadingHost(text)
  if (host) return parseUrl(`${LOCAL_HOSTS.has(host) ? 'http' : 'https'}://${text}`)?.href ?? null
  return /^https?:\/\/./i.test(text) ? (parseUrl(text)?.href ?? null) : null
}

/** Вызывается для текста, который не адрес: `http(s)` здесь — адрес с ошибкой. */
function hasUnsupportedScheme(text: string): boolean {
  const [, scheme, rest] = SCHEME_RE.exec(text) ?? []
  if (!scheme) return false
  return (
    rest.startsWith('//') || (UNSUPPORTED_SCHEMES.has(scheme.toLowerCase()) && rest !== '' && !SPACE_RE.test(rest[0]))
  )
}

/** Абсолютный путь: `/папка/…`, `~/…`, `C:\…`, `\\сервер\…`. Одна часть (`/start`) — запрос. */
function isLocalPath(text: string): boolean {
  if (text.startsWith('~/') || text.startsWith('\\\\') || /^[a-z]:[/\\]/i.test(text)) return true
  if (!text.startsWith('/')) return false
  const [folder, ...tail] = text.replace(/^\/+/, '').split('/')
  return tail.length > 0 && !SPACE_RE.test(folder)
}

export function resolveInput(input: string): Resolved | null {
  const text = input.replace(EDGE_SPACE_RE, '')
  if (!text) return null
  const url = webAddress(text)
  if (url) return { kind: 'url', url }
  if (hasUnsupportedScheme(text) || isLocalPath(text)) return { kind: 'unsupported' }
  return { kind: 'search', query: text }
}
