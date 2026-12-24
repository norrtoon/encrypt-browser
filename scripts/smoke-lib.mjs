// Общее для проверок через Chrome DevTools Protocol: windows-smoke.mjs, tabs-smoke.mjs.
// Первый аргумент скрипта — порт. Без зависимостей: Node ≥ 22 (встроенный WebSocket).

export const port = Number(process.argv[2] ?? 9222)
export const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
let failures = 0
export const check = (ok, name, detail) => {
  console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}${detail === undefined ? '' : `  (${JSON.stringify(detail)})`}`)
  if (!ok) failures++
}
export async function waitFor(fn, timeout = 8000) {
  const end = Date.now() + timeout
  while (Date.now() < end) {
    const value = await fn()
    if (value) return value
    await sleep(50)
  }
  return null
}
export const pages = async () =>
  (await (await fetch(`http://127.0.0.1:${port}/json/list`)).json()).filter((t) => t.type === 'page')

export async function connect(target) {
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
  const call = (method, params = {}) =>
    new Promise((r) => {
      if (ws.readyState !== WebSocket.OPEN) return r(undefined)
      pending.set(++id, (msg) => r(msg.result))
      ws.send(JSON.stringify({ id, method, params }))
    })
  const evaluate = async (expression) =>
    (await call('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true, userGesture: true }))?.result?.value
  return { id: target.id, call, evaluate, close: () => ws.close() }
}

/** Интерфейс окна: запоминает последние события ядра. */
export async function openUi(target) {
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
export const uiTargets = async () => (await pages()).filter((t) => t.url.startsWith('encrypt://ui/'))

/** Итог и код выхода. */
export function finish() {
  console.log(failures ? `\n${failures} FAIL` : '\nВсё прошло')
  process.exit(failures ? 1 : 0)
}
