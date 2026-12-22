#!/usr/bin/env node
// Проверка поиска из адресной строки, нескольких окон и восстановления закрытого
// (задание 1.3, docs/windows.md, docs/search.md) через Chrome DevTools Protocol.
// Без зависимостей: Node ≥ 22 (встроенный WebSocket). Профиль — новый: проверка ждёт
// поисковик по умолчанию.
//
// Запуск:
//   dist/Encrypt.app/Contents/MacOS/Encrypt --remote-debugging-port=9222 \
//       --profile-dir=/tmp/encrypt-windows --url=https://example.com 2> /tmp/encrypt.log &
//   node scripts/windows-smoke.mjs 9222 /tmp/encrypt.log
//
// Второй аргумент (лог браузера) не обязателен: по нему видно, что неподдерживаемый ввод
// в лог не попал. Сеть нужна: example.com, example.org, google.com.

import { readFileSync } from 'node:fs'
import { createServer } from 'node:http'

const port = Number(process.argv[2] ?? 9222)
const log = process.argv[3]
const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
let failures = 0
const check = (ok, name, detail) => {
  console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}${detail === undefined ? '' : `  (${JSON.stringify(detail)})`}`)
  if (!ok) failures++
}
async function waitFor(fn, timeout = 8000) {
  const end = Date.now() + timeout
  while (Date.now() < end) {
    const value = await fn()
    if (value) return value
    await sleep(50)
  }
  return null
}
const pages = async () =>
  (await (await fetch(`http://127.0.0.1:${port}/json/list`)).json()).filter((t) => t.type === 'page')

async function connect(target) {
  const ws = new WebSocket(target.webSocketDebuggerUrl)
  let id = 0
  const pending = new Map()
  ws.onmessage = (m) => {
    const msg = JSON.parse(m.data)
    pending.get(msg.id)?.(msg)
    pending.delete(msg.id)
  }
  // Окно могло закрыться раньше ответа: не ждём его вечно.
  ws.onclose = () => pending.forEach((resolve) => resolve({}))
  await new Promise((r, j) => ((ws.onopen = r), (ws.onerror = j)))
  const evaluate = (expression) =>
    new Promise((r) => {
      if (ws.readyState !== WebSocket.OPEN) return r(undefined)
      pending.set(++id, (msg) => r(msg.result?.result?.value))
      ws.send(
        JSON.stringify({
          id,
          method: 'Runtime.evaluate',
          params: { expression, awaitPromise: true, returnByValue: true, userGesture: true },
        }),
      )
    })
  return { id: target.id, evaluate, close: () => ws.close() }
}

/** Интерфейс окна: запоминает последние события ядра. */
async function openUi(target) {
  if (!target) {
    console.log('FAIL  окна нет, дальше проверять нечего')
    process.exit(1)
  }
  const ui = await connect(target)
  // Приёмник событий ставит скрипт страницы: до него подменять нечего.
  await waitFor(() => ui.evaluate(`!!window.__encryptReceive && !!document.querySelector('.tab')`))
  await ui.evaluate(`(() => {
    if (window.__smoke) return
    window.__smoke = { tabs: null, unsupported: 0 }
    const prev = window.__encryptReceive
    window.__encryptReceive = (e) => {
      prev(e)
      if (e.type === 'TabsChanged') window.__smoke.tabs = e
      if (e.type === 'TabUpdated') {
        const list = window.__smoke.tabs?.tabs
        const i = list?.findIndex((t) => t.id === e.tab.id) ?? -1
        if (i >= 0) list[i] = e.tab
      }
      if (e.type === 'AddressUnsupported') window.__smoke.unsupported++
    }
  })()`)
  ui.send = (command) => ui.evaluate(`window.encryptIpc.send(${JSON.stringify(JSON.stringify(command))})`)
  ui.tabs = () => ui.evaluate('window.__smoke.tabs')
  ui.dom = () =>
    ui.evaluate(`[...document.querySelectorAll('.tab:not([aria-hidden])')].map((t) => ({ id: Number(t.dataset.sortId),
      active: t.getAttribute('aria-selected') === 'true' }))`)
  // Список мог прийти до нас: перенос вкладки на её же место присылает его снова.
  const [tab] = await ui.dom()
  await ui.send({ type: 'MoveTab', id: tab.id, index: 0 })
  await waitFor(ui.tabs)
  /** Ввод в адресную строку и Enter. */
  ui.type = (text) =>
    ui.evaluate(`(() => {
      const input = document.querySelector('.address input')
      input.focus()
      input.value = ${JSON.stringify(text)}
      input.dispatchEvent(new Event('input', { bubbles: true }))
      input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }))
    })()`)
  ui.address = () =>
    ui.evaluate(`({ value: document.querySelector('.address input').value,
      error: document.querySelector('.address [role=alert]')?.textContent ?? null,
      focused: document.activeElement === document.querySelector('.address input') })`)
  return ui
}
const uiTargets = async () => (await pages()).filter((t) => t.url.startsWith('encrypt://ui/'))

const first = await waitFor(async () => (await uiTargets())[0])
if (!first) {
  console.log('FAIL  интерфейс не найден')
  process.exit(1)
}
const a = await openUi(first)
await waitFor(async () => (await pages()).some((t) => t.url.startsWith('https://example.com')), 15000)

// --- Адресная строка ---------------------------------------------------------
const [tabA] = (await a.dom()).map((t) => t.id)
const activeUrl = async (ui) => {
  const state = await ui.tabs()
  return state?.tabs.find((t) => t.id === state.active)?.url
}
await a.send({ type: 'NewTab' })
await waitFor(async () => (await a.dom()).length === 2)

await a.type('кот & пёс')
const searched = await waitFor(async () =>
  (await pages()).find((t) => /google\.[a-z.]+\/(search|sorry|url)|consent\.google/.test(t.url)), 15000)
check(!!searched, 'запрос из адресной строки уходит в Google', searched?.url.slice(0, 80))
check(!searched || /q(=|%3D)%D0%BA%D0%BE%D1%82|%25D0%25BA/i.test(searched.url), 'запрос закодирован')

await a.type('example.org/?next=https://example.com/')
check(
  !!(await waitFor(async () => (await activeUrl(a)) === 'https://example.org/?next=https://example.com/')),
  'адрес с другим адресом внутри открывается',
  await activeUrl(a),
)
const secrets = ['file:///Users/secret-1/x', 'https://example.org:99999/?token=secret-2', 'data:text/html,secret-3', '/Users/secret-4/x']
for (const secret of secrets) {
  const before = (await pages()).map((t) => t.url).sort()
  await a.type(secret)
  const shown = await waitFor(async () => {
    const s = await a.address()
    return s.error === 'Адрес не поддерживается' && s.value === secret && s.focused ? s : null
  }, 2000)
  check(!!shown, `не поддерживается, ввод на месте: ${secret.split('secret')[0]}…`, shown ?? (await a.address()))
  await sleep(300)
  const after = (await pages()).map((t) => t.url).sort()
  check(!after.some((url) => url.includes('secret')) && before.length === after.length, '  …перехода не было')
}
await a.evaluate(`document.querySelector('.address input').dispatchEvent(
  new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))`)
const cleared = await waitFor(async () => {
  const s = await a.address()
  return s.error === null && s.value.startsWith('https://example.org/') ? s : null
}, 2000)
check(!!cleared, 'Esc возвращает адрес страницы', cleared ?? (await a.address()))

// --- Страница новой вкладки --------------------------------------------------
await a.send({ type: 'NewTab' })
const newTabTarget = await waitFor(async () => (await pages()).find((t) => t.url.startsWith('encrypt://newtab/')))
check(newTabTarget?.url === 'encrypt://newtab/?engine=google', 'новая вкладка получает поисковик', newTabTarget?.url)
const nt = await connect(newTabTarget)
await waitFor(() => nt.evaluate(`!!document.querySelector('.search input')`))
check(
  (await nt.evaluate(`document.activeElement === document.body &&
    getComputedStyle(document.querySelector('.search'), '::after').opacity === '0'`)) === true,
  'поле на странице не выглядит активным, пока ввод в адресной строке',
)
await nt.evaluate(`(() => {
  const input = document.querySelector('.search input')
  input.value = 'file:///Users/secret-5'
  input.dispatchEvent(new Event('input', { bubbles: true }))
  input.form.requestSubmit()
})()`)
const ntError = await waitFor(() => nt.evaluate(`document.querySelector('.search [role=alert]')?.textContent`), 2000)
check(ntError === 'Адрес не поддерживается', 'новая вкладка тоже не принимает неподдерживаемый адрес', ntError)
nt.close()

// --- Сайт не отвечает --------------------------------------------------------
// Свой сервер, чтобы не зависеть от сети: /page отвечает, остальное молчит.
const silent = createServer((request, response) => {
  if (request.url === '/page') response.end('<!doctype html><title>page</title>')
}).listen(0, '127.0.0.1')
await new Promise((r) => silent.once('listening', r))
const silentUrl = `http://127.0.0.1:${silent.address().port}/`
const lastTab = async () => (await a.tabs()).tabs.at(-1)
await a.send({ type: 'NewTab' })
await waitFor(async () => (await a.dom()).length === 4)
await a.type(silentUrl)
check(
  !!(await waitFor(async () => (await a.address()).value === silentUrl, 1000)),
  'адрес сайта, который не отвечает, виден сразу',
  (await a.address()).value,
)
const silentTab = (await lastTab()).id
await a.send({ type: 'CloseTab', id: silentTab })
await waitFor(async () => (await a.dom()).length === 3)
await a.send({ type: 'ReopenClosed' })
const silentAgain = await waitFor(async () => {
  const tab = await lastTab()
  return tab.id !== silentTab && tab.url === silentUrl ? tab : null
}, 2000)
check(!!silentAgain, '  …и вкладка с ним возвращается после закрытия')
const committed = `${silentUrl}page`
await a.type(committed)
const opened = await waitFor(async () => (await lastTab()).title === 'page', 5000)
check(!!opened, '  …и из неё открывается сайт, который отвечает')
await a.type(silentUrl)
await waitFor(async () => (await activeUrl(a)) === silentUrl, 1000)
await a.send({ type: 'Stop' })
check(
  !!(await waitFor(async () => (await activeUrl(a)) === committed, 2000)),
  '  …а «Остановить» на открытом сайте возвращает его адрес',
  await activeUrl(a),
)
silent.close()
silent.closeAllConnections()
await a.send({ type: 'CloseTab', id: (await lastTab()).id })
await waitFor(async () => (await a.dom()).length === 3)
await a.send({ type: 'ActivateTab', id: (await lastTab()).id })
await waitFor(async () => (await activeUrl(a)) === '')

// --- Два окна ----------------------------------------------------------------
await a.send({ type: 'NewWindow' })
const second = await waitFor(async () => (await uiTargets()).find((t) => t.id !== first.id))
check(!!second, 'NewWindow открывает второе окно со своим интерфейсом')
const b = await openUi(second)
await waitFor(async () => (await b.dom())?.length === 1)
const idsA = (await a.dom()).map((t) => t.id)
const idsB = (await b.dom()).map((t) => t.id)
check(idsA.length === 3 && idsB.length === 1 && !idsA.includes(idsB[0]), 'у окон разные вкладки', { idsA, idsB })
check(
  (await b.address()).focused && (await b.address()).value === '',
  'в новом окне пустая адресная строка с фокусом',
)

const activeA = (await a.dom()).find((t) => t.active)?.id
for (const command of [
  { type: 'CloseTab', id: tabA },
  { type: 'ActivateTab', id: tabA },
  { type: 'MoveTab', id: tabA, index: 2 },
  { type: 'SetTabMuted', id: tabA, muted: true },
  { type: 'ShowTabMenu', id: tabA, x: 10, y: 10 },
])
  await b.send(command)
await sleep(700)
const dom = await a.dom()
check(
  JSON.stringify(dom.map((t) => t.id)) === JSON.stringify(idsA) && dom.find((t) => t.active)?.id === activeA,
  'интерфейс окна B не управляет вкладками окна A',
  dom,
)
check(
  !(await a.evaluate(`[...document.querySelectorAll('.tab:not([aria-hidden])')].some((t) => t.ariaLabel.includes('звук выключен'))`)),
  '  …и не выключает в нём звук',
)
const urlA = await activeUrl(a)
await b.type('example.com/?b')
check(
  !!(await waitFor(async () => (await activeUrl(b)) === 'https://example.com/?b')),
  'переход в окне B — в его вкладке',
)
check((await activeUrl(a)) === urlA, '  …окно A осталось на месте', urlA)

// --- Восстановление закрытого ------------------------------------------------
const middle = idsA[1]
const middleUrl = (await a.tabs()).tabs[1].url
await a.send({ type: 'CloseTab', id: middle })
await waitFor(async () => (await a.dom()).length === 2)
await b.send({ type: 'ReopenClosed' })
const reopened = await waitFor(async () => {
  const state = await a.tabs()
  return state.tabs.length === 3 && state.tabs[1].id !== middle && state.active === state.tabs[1].id ? state : null
})
check(!!reopened, 'закрытая вкладка возвращается в своё окно на прежнее место', (await a.tabs()).tabs.map((t) => t.id))
check(
  !!(await waitFor(async () => (await a.tabs()).tabs[1].url === middleUrl)),
  '  …с прежним адресом',
  (await a.tabs()).tabs[1].url,
)

// Окно целиком: закрываем его последней вкладкой.
await b.send({ type: 'NewTab', url: 'https://example.org/?b2' })
await waitFor(async () => (await b.dom()).length === 2)
await b.send({ type: 'CloseTab', id: (await b.dom())[1].id })
await waitFor(async () => (await b.dom()).length === 1)
await b.send({ type: 'CloseTab', id: (await b.dom())[0].id })
check(!!(await waitFor(async () => (await uiTargets()).length === 1)), 'последняя вкладка закрывает только своё окно')
b.close()
check((await a.dom()).length === 3, '  …вкладки другого окна на месте')

await a.send({ type: 'ReopenClosed' })
const third = await waitFor(async () => (await uiTargets()).find((t) => t.id !== first.id))
check(!!third, 'закрытое окно восстанавливается')
const c = await openUi(third)
await waitFor(async () => (await c.dom())?.length === 1)
await a.send({ type: 'ReopenClosed' })
const both = await waitFor(async () => {
  const state = await c.tabs()
  return state?.tabs.length === 2 && state.tabs[0].url === 'https://example.com/?b' ? state.tabs.map((t) => t.url) : null
})
check(both?.[1] === 'https://example.org/?b2', '  …и вкладка, закрытая в нём раньше, возвращается в него', both)

// Убираем за собой: остаётся первое окно.
for (const { id } of await c.dom()) await c.send({ type: 'CloseTab', id })
check(!!(await waitFor(async () => (await uiTargets()).length === 1)), 'лишнее окно закрыто')
c.close()
a.close()

if (log) check(!readFileSync(log, 'utf8').includes('secret'), 'неподдерживаемый ввод не попал в лог')
console.log(failures ? `\n${failures} FAIL` : '\nВсё прошло')
process.exit(failures ? 1 : 0)
