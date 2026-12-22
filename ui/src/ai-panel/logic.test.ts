import { describe, expect, test } from 'vitest'
import { canAllow, decide, decisionsFor, Grants, scopeOf, visibleText, type Press } from './confirm'
import { draftOf, emptyDraft, isLocal, sourceName, validateDraft } from './models'
import type { ConfirmKind, ConfirmRequest, ModelInfo } from './types'

const base = { id: '1', pageUrl: 'https://aurora.example/tour?id=7' }
const form = (targetUrl = 'https://aurora.example/send'): ConfirmRequest => ({
  ...base,
  kind: 'form',
  targetUrl,
  button: 'Отправить',
  fields: [],
})
const purchase: ConfirmRequest = { ...base, kind: 'purchase', items: [], total: '1 €', payment: '' }
const script: ConfirmRequest = { ...base, kind: 'script', code: '1' }
const navigate: ConfirmRequest = { ...base, kind: 'navigate', targetUrl: 'https://stays.example/a?b=c' }
const ALL = [form(), purchase, navigate, script]
const KINDS: ConfirmKind[] = ALL.map((r) => r.kind)

describe('подтверждения', () => {
  test('для покупок и run_js нет «Разрешать на этом сайте»', () => {
    expect(ALL.filter((r) => decisionsFor(r).includes('site')).map((r) => r.kind)).toEqual(['form', 'navigate'])
    expect(decide(purchase, 'pending', 'site')).toBe('pending')
    expect(decide(script, 'pending', 'site')).toBe('pending')
    expect(decide(form(), 'pending', 'site')).toBe('site')
  })

  test('форма с отправкой на другой сайт тоже только «один раз»', () => {
    const foreign = form('https://evil.example/collect')
    expect(decisionsFor(foreign)).toEqual(['deny', 'once'])
    expect(decide(foreign, 'pending', 'site')).toBe('pending')
  })

  test('ответ даётся один раз; после «Стоп» разрешить нельзя', () => {
    expect(decide(form(), 'denied', 'once')).toBe('denied')
    expect(decide(form(), 'cancelled', 'once')).toBe('cancelled')
    expect(decide(form(), 'once', 'deny')).toBe('once')
  })

  test('Enter не подтверждает форму, покупку и код', () => {
    expect(KINDS.filter((k) => canAllow(k, 'enter', true))).toEqual(['navigate'])
    for (const k of KINDS) {
      expect(canAllow(k, 'pointer', true)).toBe(true)
      expect(canAllow(k, 'space', true)).toBe(true)
    }
  })

  test('сразу после появления и от удержания клавиши кнопка не срабатывает', () => {
    for (const k of KINDS)
      for (const p of ['pointer', 'enter', 'space'] as Press[]) {
        expect(canAllow(k, p, false)).toBe(false)
        expect(canAllow(k, p, true, true)).toBe(false)
      }
  })

  test('разрешение: только тот же вид действия и точный адрес', () => {
    const g = new Grants()
    g.allow(form())
    expect(g.has(form())).toBe(true)
    expect(g.has(form('https://evil.example/collect'))).toBe(false)
    expect(g.has({ ...form(), pageUrl: 'https://sub.aurora.example/' } as ConfirmRequest)).toBe(false)
    expect(g.has({ ...form(), pageUrl: 'http://aurora.example/' } as ConfirmRequest)).toBe(false)
    expect(g.has(navigate)).toBe(false)
  })

  test('покупку и код запомнить нельзя', () => {
    const g = new Grants()
    g.allow(purchase)
    g.allow(script)
    expect(g.has(purchase) || g.has(script)).toBe(false)
  })

  test('переход разрешается для нового сайта, а не для текущего', () => {
    expect(scopeOf(navigate)).toBe('https://stays.example')
    expect(scopeOf(form())).toBe('https://aurora.example')
  })

  test('невидимые символы видны', () => {
    expect(visibleText('a\u202eb\u200bc')).toBe('a⟨U+202E⟩b⟨U+200B⟩c')
    expect(visibleText('обычный текст\nстрока 👩‍💻')).toBe('обычный текст\nстрока 👩‍💻')
  })
})

describe('модели', () => {
  const saved: ModelInfo = {
    id: 'r',
    name: 'Router',
    kind: 'compatible',
    model: 'x/y',
    baseUrl: 'https://openrouter.ai/api/v1',
    hasKey: true,
  }

  test('локальная — только loopback', () => {
    const at = (baseUrl: string) => isLocal({ kind: 'compatible', baseUrl })
    expect(at('http://localhost:11434/v1')).toBe(true)
    expect(at('http://127.0.0.1:1234/v1')).toBe(true)
    expect(at('http://localhost.evil.example/v1')).toBe(false)
    expect(at('http://192.168.1.5:11434/v1')).toBe(false)
    expect(isLocal({ kind: 'openai', baseUrl: 'http://localhost/' })).toBe(false)
  })

  test('источник', () => {
    expect(sourceName({ kind: 'anthropic', baseUrl: null })).toBe('Anthropic')
    expect(sourceName(saved)).toBe('OpenRouter')
    expect(sourceName({ kind: 'compatible', baseUrl: 'https://llm.corp.example/v1' })).toBe('llm.corp.example')
  })

  test('облачным провайдерам нужны ключ и модель, локальному серверу ключ не нужен', () => {
    expect(Object.keys(validateDraft(emptyDraft())).sort()).toEqual(['apiKey', 'model'])
    const local = { ...emptyDraft(), kind: 'compatible' as const, model: 'llama', baseUrl: 'http://localhost:11434/v1' }
    expect(validateDraft(local)).toEqual({})
  })

  test('ключ не уходит по http и на чужой адрес', () => {
    const d = draftOf(saved)
    expect(d.apiKey).toBe('')
    expect(validateDraft(d, saved)).toEqual({})
    expect(validateDraft({ ...d, baseUrl: 'https://evil.example/v1' }, saved)).toHaveProperty('apiKey')
    expect(validateDraft({ ...d, baseUrl: 'http://openrouter.ai/v1' }, saved)).toHaveProperty('baseUrl')
    expect(validateDraft({ ...d, kind: 'openai' }, saved)).toHaveProperty('apiKey')
    expect(validateDraft({ ...d, baseUrl: 'http://lan.example/v1', apiKey: 'k' }, null)).toHaveProperty('baseUrl')
  })

  test.each(['', 'localhost', 'ftp://a.b', 'https://u:p@a.b/v1'])('плохой адрес: %j', (baseUrl) => {
    expect(validateDraft({ ...emptyDraft(), kind: 'compatible', model: 'm', baseUrl })).toHaveProperty('baseUrl')
  })
})
