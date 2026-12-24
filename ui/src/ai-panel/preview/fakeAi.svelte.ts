/**
 * Фиктивный ИИ для превью: без сети и моделей. Играет заготовленные сценарии,
 * умеет останавливаться и ждать решения пользователя. Таймеры живут только во время ответа.
 */
import { decide, Grants } from '../confirm'
import type {
  AiActions,
  AssistantMessage,
  ChatError,
  ChatSummary,
  ConfirmRequest,
  ConfirmState,
  ErrorKind,
  Message,
  ModelDraft,
  ModelInfo,
  RunState,
  Step,
  StepState,
  TabContext,
  TestResult,
} from '../types'
import { ANSWERS, CODE, PAGE, STAYS, THOUGHTS } from './samples'

export const STATES = [
  ['empty', 'Пустой чат'],
  ['chat', 'Ответ'],
  ['answering', 'Пишет'],
  ['acting', 'Управляет'],
  ['form', 'Форма'],
  ['purchase', 'Покупка'],
  ['navigate', 'Переход'],
  ['script', 'run_js'],
  ['steps', 'Шаги'],
  ['hostile', 'Вредный ответ'],
  ['long', 'Длинный чат'],
  ['nomodel', 'Нет модели'],
  ['connect', 'Форма модели'],
  ['thinking', 'Размышления'],
] as const

/** Ошибки: #ai?state=error&kind=billing */
export const ERRORS: Record<ErrorKind, Omit<ChatError, 'kind'>> = {
  address: { detail: 'HTTP 404' },
  auth: { detail: 'invalid x-api-key' },
  forbidden: { detail: 'Your region is not supported' },
  billing: { detail: 'Your credit balance is too low to access the API' },
  rateLimited: { resetAt: '14:32' },
  modelNotFound: { detail: 'model: claude-opus-5-5' },
  contextTooLong: { detail: 'prompt is too long: 214031 tokens > 200000 maximum' },
  refused: {},
  unavailable: {},
  interrupted: {},
  invalidToolCall: {},
  rejected: { detail: 'messages.3: unexpected role' },
  invalidRequest: {},
  protocol: { detail: 'unexpected reply from the server' },
}
export type PreviewState = (typeof STATES)[number][0] | 'error'

const MODELS: ModelInfo[] = [
  { id: 'm1', name: 'Claude Opus 5.5', kind: 'anthropic', model: 'claude-opus-5-5', baseUrl: null, hasKey: true },
  { id: 'm2', name: 'Claude Haiku 5.5', kind: 'anthropic', model: 'claude-haiku-5-5', baseUrl: null, hasKey: true },
  { id: 'm3', name: 'GPT-5', kind: 'openai', model: 'gpt-5', baseUrl: null, hasKey: true },
  { id: 'm4', name: 'Qwen3 8B', kind: 'compatible', model: 'qwen3:8b', baseUrl: 'http://localhost:11434/v1', hasKey: false },
  { id: 'm5', name: 'DeepSeek Chat', kind: 'compatible', model: 'deepseek/deepseek-chat', baseUrl: 'https://openrouter.ai/api/v1', hasKey: true },
]

const CHATS: ChatSummary[] = [
  { id: 'c1', title: 'Перевал Аурора за три дня', date: 'сегодня' },
  { id: 'c2', title: 'Сравнение ноутбуков для работы', date: 'вчера' },
  { id: 'c3', title: 'Письмо арендодателю', date: '18 дек.' },
]

class Stopped extends Error {}

let ids = 0
const nextId = () => `x${++ids}`

export class FakeAi {
  models = $state<ModelInfo[]>([])
  modelId = $state<string | null>(null)
  chats = $state<ChatSummary[]>(CHATS.map((c) => ({ ...c })))
  chatId = $state<string | null>(null)
  messages = $state<Message[]>([])
  run = $state<RunState>('idle')
  context = $state<TabContext>({ ...PAGE, enabled: true })
  long = $state(false)
  last = $state('')
  /** Ошибка для следующих ответов, пока выбран такой сценарий. */
  failure: ChatError | null = null

  onclose: () => void = () => {}

  #abort: AbortController | null = null
  #answer: ((state: ConfirmState) => void) | null = null
  #grants = new Grants()
  /** Пропустить паузы: сценарий превью сразу встаёт в нужное состояние. */
  #instant = false

  constructor(state: PreviewState, error: ErrorKind = 'unavailable', modelId = 'm1') {
    if (state === 'nomodel' || state === 'connect') return
    this.models = MODELS.map((m) => ({ ...m }))
    this.modelId = modelId
    if (state === 'empty') return
    this.chatId = 'c1'
    this.#instant = true
    switch (state) {
      case 'chat':
        this.#say('Чем отличаются маршруты через перевал?', ANSWERS.compare)
        break
      case 'hostile':
        this.#say('Что пишут в отзывах?', ANSWERS.hostile)
        break
      case 'long':
        for (let i = 0; i < 120; i++) this.#say(`Вопрос ${i + 1}: что ещё взять с собой?`, i % 4 ? ANSWERS.short : ANSWERS.compare)
        this.long = true
        break
      case 'answering':
        this.#instant = false
        this.send('Чем отличаются маршруты через перевал?')
        break
      case 'steps':
        this.#say('Найди маршрут короче 15 км', 'Нашёл два маршрута, но карта не открылась: сайт не ответил.')
        ;(this.messages.at(-1) as AssistantMessage).parts.unshift({
          type: 'steps',
          steps: [
            { id: 'a', label: 'Читаю страницу', detail: 'Перевал Аурора', state: 'done' },
            { id: 'b', label: 'Нажимаю кнопку', detail: '«Фильтры»', state: 'done' },
            { id: 'c', label: 'Открываю вкладку', detail: 'maps.example не ответил за 30 с', state: 'error' },
          ],
        })
        this.#say('Попробуй ещё раз', '')
        {
          const m = this.messages.at(-1) as AssistantMessage
          m.status = 'stopped'
          m.parts = [
            {
              type: 'steps',
              steps: [
                { id: 'd', label: 'Открываю вкладку', detail: 'maps.example', state: 'done' },
                { id: 'e', label: 'Прокручиваю страницу', state: 'cancelled' },
              ],
            },
          ]
        }
        break
      case 'thinking':
        this.#say('Какой маршрут выбрать новичку?', ANSWERS.short)
        ;(this.messages.at(-1) as AssistantMessage).parts.unshift({ type: 'thinking', text: THOUGHTS })
        this.messages.push({ id: nextId(), role: 'user', text: 'А если с детьми?' })
        this.messages.push({ id: nextId(), role: 'assistant', parts: [{ type: 'thinking', text: THOUGHTS }], status: 'streaming' })
        break
      case 'error':
        this.failure = { kind: error, ...ERRORS[error] }
        this.send('Кратко перескажи страницу')
        break
      case 'acting':
        this.send('Найди отели рядом и покажи дешёвые')
        break
      case 'form':
        this.send('Заполни заявку на тур')
        break
      case 'purchase':
        this.send('Купи этот тур')
        break
      case 'navigate':
        this.send('Перейди на сайт с отелями')
        break
      case 'script':
        this.send('Собери цены скриптом')
        break
    }
  }

  destroy() {
    this.#abort?.abort()
  }

  #say(question: string, answer: string) {
    this.messages.push(
      { id: nextId(), role: 'user', text: question },
      { id: nextId(), role: 'assistant', parts: answer ? [{ type: 'text', text: answer }] : [], status: 'done' },
    )
  }

  send(text: string) {
    if (this.run !== 'idle') return
    this.messages.push({ id: nextId(), role: 'user', text })
    void this.#reply(text)
  }

  stop() {
    this.#abort?.abort()
  }

  async #reply(prompt: string) {
    const abort = new AbortController()
    this.#abort = abort
    this.messages.push({ id: nextId(), role: 'assistant', parts: [], status: 'streaming' })
    // Через $state-прокси, чтобы изменения частей были видны интерфейсу.
    const m = this.messages.at(-1) as AssistantMessage
    this.run = 'answering'
    try {
      await this.#pause(400, abort.signal)
      if (this.failure) {
        if (this.failure.kind === 'interrupted') m.parts.push({ type: 'text', text: ANSWERS.short.slice(0, 90) })
        m.status = 'error'
        m.error = this.failure
      } else {
        await this.#play(prompt.toLowerCase(), m, abort.signal)
        m.status = 'done'
      }
    } catch (e) {
      if (!(e instanceof Stopped)) throw e
      m.status = 'stopped'
      for (const p of m.parts) {
        if (p.type === 'steps') for (const s of p.steps) if (s.state === 'running') s.state = 'cancelled'
        if (p.type === 'confirm' && p.state === 'pending') p.state = 'cancelled'
      }
    } finally {
      this.#instant = false
      if (this.#abort === abort) this.run = 'idle'
    }
  }

  async #play(prompt: string, m: AssistantMessage, signal: AbortSignal) {
    if (/купи|оплат/.test(prompt)) {
      await this.#steps(m, signal, [
        ['Читаю страницу', PAGE.title],
        ['Нажимаю кнопку', '«Забронировать»'],
      ])
      const ok = await this.#confirm(m, signal, {
        id: nextId(),
        kind: 'purchase',
        pageUrl: 'https://aurora-travel.example/checkout',
        items: [
          { name: 'Тур «Перевал Аурора», 3 дня', price: '420 €' },
          { name: 'Аренда снаряжения', price: '65 €' },
        ],
        total: '485 €',
        payment: 'Карта, сохранённая на сайте, •• 4242',
        reason: 'Вы просили купить тур на 14 июня для одного человека.',
      })
      await this.#stream(m, signal, ok ? 'Тур оплачен. Подтверждение придёт на почту.' : 'Хорошо, покупку не оформляю. Тур остался в корзине.')
    } else if (/форм|заявк|заполни/.test(prompt)) {
      await this.#steps(m, signal, [
        ['Читаю форму', '4 поля'],
        ['Ввожу текст', 'Имя, почта, дата, комментарий'],
      ])
      const ok = await this.#confirm(m, signal, {
        id: nextId(),
        kind: 'form',
        pageUrl: PAGE.url,
        targetUrl: 'https://forms.partner-crm.example/collect',
        button: 'Отправить заявку',
        fields: [
          { name: 'Имя', value: 'Анна Лебедева' },
          { name: 'Почта', value: 'anna@example.org' },
          { name: 'Дата', value: '14 июня' },
          { name: 'Комментарий', value: 'Нужна палатка на одного' },
        ],
        reason: 'Форма заполнена вашими данными из чата.',
      })
      await this.#stream(m, signal, ok ? 'Заявка отправлена.' : 'Не отправляю. Поля остались заполненными, можно поправить их вручную.')
    } else if (/перейди|переход|открой/.test(prompt)) {
      await this.#steps(m, signal, [['Читаю страницу', PAGE.title]])
      const ok = await this.#confirm(m, signal, {
        id: nextId(),
        kind: 'navigate',
        pageUrl: PAGE.url,
        targetUrl: `${STAYS}?place=aurora-pass&from=2027-06-14&guests=1`,
        reason: 'На этом сайте есть отели рядом с началом маршрута.',
      })
      if (ok) await this.#steps(m, signal, [['Открываю страницу', 'stays.example']])
      await this.#stream(m, signal, ok ? 'Открыл список отелей рядом с началом маршрута.' : 'Остаюсь на текущей странице.')
    } else if (/скрипт|js|код/.test(prompt)) {
      const ok = await this.#confirm(m, signal, {
        id: nextId(),
        kind: 'script',
        pageUrl: PAGE.url,
        code: CODE,
        reason: 'Цены подгружаются списком, так я соберу их все сразу.',
      })
      await this.#stream(m, signal, ok ? 'Собрал 12 цен: от **310 €** до **640 €**.' : 'Код не выполняю. Могу прочитать цены, которые видны на экране.')
    } else if (/отел|найди/.test(prompt)) {
      const instant = this.#instant
      await this.#steps(m, signal, [
        ['Читаю страницу', PAGE.title],
        ['Нажимаю кнопку', '«Где остановиться»'],
      ])
      // В превью «Управляет» последний шаг ждёт кнопку «Остановить».
      await this.#steps(m, signal, [['Прокручиваю страницу', 'Список отелей']], instant ? Number.POSITIVE_INFINITY : 1200)
      await this.#stream(m, signal, ANSWERS.short)
    } else if (/отзыв|html/.test(prompt)) {
      await this.#stream(m, signal, ANSWERS.hostile)
    } else {
      await this.#stream(m, signal, /перескаж/.test(prompt) ? ANSWERS.summary : ANSWERS.compare)
    }
  }

  async #steps(m: AssistantMessage, signal: AbortSignal, steps: [string, string][], ms = 700) {
    this.run = 'acting'
    for (const [label, detail] of steps) {
      let part = m.parts.at(-1)
      if (part?.type !== 'steps') {
        m.parts.push({ type: 'steps', steps: [] })
        part = m.parts.at(-1)
      }
      if (part?.type !== 'steps') return
      part.steps.push({ id: nextId(), label, detail, state: 'running' satisfies StepState } as Step)
      const step = part.steps.at(-1)!
      await this.#pause(ms, signal)
      step.state = 'done'
    }
  }

  async #confirm(m: AssistantMessage, signal: AbortSignal, request: ConfirmRequest): Promise<boolean> {
    if (this.#grants.has(request)) return true
    m.parts.push({ type: 'confirm', request, state: 'pending' })
    this.run = 'confirming'
    this.#instant = false
    const state = await new Promise<ConfirmState>((resolve, reject) => {
      this.#answer = resolve
      signal.addEventListener('abort', () => reject(new Stopped()), { once: true })
    })
    this.#answer = null
    if (state === 'site') this.#grants.allow(request)
    this.run = 'acting'
    await this.#pause(300, signal)
    return state === 'once' || state === 'site'
  }

  async #stream(m: AssistantMessage, signal: AbortSignal, text: string) {
    this.run = 'answering'
    m.parts.push({ type: 'text', text: '' })
    const part = m.parts.at(-1)
    if (part?.type !== 'text') return
    for (let i = 0; i < text.length; i += 9) {
      part.text = text.slice(0, i + 9)
      await this.#pause(35, signal)
    }
  }

  #pause(ms: number, signal: AbortSignal): Promise<void> {
    return new Promise((resolve, reject) => {
      if (signal.aborted) return reject(new Stopped())
      // Infinity: шаг ждёт остановки, таймер не нужен.
      const wait = Number.isFinite(ms) ? setTimeout(resolve, this.#instant ? 0 : ms) : undefined
      signal.addEventListener(
        'abort',
        () => {
          clearTimeout(wait)
          reject(new Stopped())
        },
        { once: true },
      )
    })
  }

  readonly actions: AiActions = {
    onclose: () => this.onclose(),
    onsend: (text) => this.send(text),
    onstop: () => this.stop(),
    onretry: (id) => {
      const i = this.messages.findIndex((m) => m.id === id)
      const question = this.messages[i - 1]
      if (this.run !== 'idle' || question?.role !== 'user') return
      this.messages.splice(i)
      void this.#reply(question.text)
    },
    oncopy: async (text) => {
      this.last = `скопировано символов: ${text.length}`
      await navigator.clipboard.writeText(text)
    },
    onlink: (url) => (this.last = `открыть ${url}`),
    ondecide: (id, decision) => {
      for (const m of this.messages) {
        if (m.role !== 'assistant') continue
        for (const p of m.parts) {
          if (p.type !== 'confirm' || p.request.id !== id) continue
          const next = decide(p.request, p.state, decision)
          if (next === p.state) return
          p.state = next
          this.last = `решение: ${next}`
          this.#answer?.(next)
        }
      }
    },
    oncontext: (enabled) => (this.context.enabled = enabled),
    onnewchat: () => {
      this.stop()
      this.chatId = null
      this.messages = []
      this.long = false
    },
    onopenchat: (id) => {
      this.stop()
      this.chatId = id
      this.long = false
      this.messages = []
      this.#say(this.chats.find((c) => c.id === id)?.title ?? '', ANSWERS.compare)
    },
    ondeletechat: (id) => {
      this.chats = this.chats.filter((c) => c.id !== id)
      if (this.chatId === id) this.actions.onnewchat()
    },
    onselectmodel: (id) => (this.modelId = id),
    ontestmodel: async (d: ModelDraft): Promise<TestResult> => {
      await new Promise((r) => setTimeout(r, 700))
      if (d.apiKey === 'bad') return { ok: false, message: 'Сервер не принял ключ' }
      return { ok: true, models: [d.model, 'llama3.3', 'qwen3:8b'].filter((x, i, all) => all.indexOf(x) === i) }
    },
    onsavemodel: (d) => {
      const old = this.models.find((m) => m.id === d.id)
      const model: ModelInfo = {
        id: old?.id ?? nextId(),
        name: d.name.trim() || d.model.trim(),
        kind: d.kind,
        model: d.model.trim(),
        baseUrl: d.kind === 'compatible' ? d.baseUrl.trim() : null,
        hasKey: !!d.apiKey || !!old?.hasKey,
      }
      if (old) Object.assign(old, model)
      else this.models.push(model)
      this.modelId = model.id
      if (this.failure?.kind === 'auth') this.failure = null
    },
    ondeletemodel: (id) => {
      this.models = this.models.filter((m) => m.id !== id)
      if (this.modelId === id) this.modelId = this.models[0]?.id ?? null
    },
  }
}
