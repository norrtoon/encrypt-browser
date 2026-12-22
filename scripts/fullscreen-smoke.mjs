#!/usr/bin/env node
// Проверка полноэкранного режима страницы и Esc (docs/fullscreen.md) через Chrome
// DevTools Protocol. Без зависимостей: Node ≥ 22 (встроенный WebSocket).
//
// Запуск:
//   dist/Encrypt.app/Contents/MacOS/Encrypt --remote-debugging-port=9222 --use-mock-keychain \
//       --profile-dir=/tmp/encrypt-smoke --url=https://example.com &
//   # щёлкнуть по окну Encrypt: Fullscreen API работает только в активном окне
//   node scripts/fullscreen-smoke.mjs 9222
//
// Вкладки — Alloy (docs/tabs.md), а CDP управляет окном (Browser.setWindowBounds) только
// у окон Chrome. Поэтому полноэкранный режим окна (меню «Вид», Cmd+Ctrl+F, Fn+F, зелёная
// кнопка, удержание Esc) проверяется вручную, а здесь — режим страницы: размер окна
// видно по outerWidth/outerHeight страницы. Сеть нужна: страница example.com.

const port = Number(process.argv[2] ?? 9222)
const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
let failures = 0
const check = (ok, name, detail = '') => {
  console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}${detail ? `  (${detail})` : ''}`)
  if (!ok) failures++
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
  await new Promise((r, j) => ((ws.onopen = r), (ws.onerror = j)))
  const call = (method, params = {}) =>
    new Promise((r) => {
      const i = ++id
      pending.set(i, r)
      ws.send(JSON.stringify({ id: i, method, params }))
    })
  const evaluate = async (expression) =>
    (
      await call('Runtime.evaluate', {
        expression,
        awaitPromise: true,
        returnByValue: true,
        userGesture: true,
      })
    ).result?.result?.value
  return { call, evaluate, close: () => ws.close() }
}

async function waitFor(fn, timeout = 5000) {
  const end = Date.now() + timeout
  while (Date.now() < end) {
    const v = await fn()
    if (v) return v
    await sleep(100)
  }
  return null
}

const ESC = { key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27, nativeVirtualKeyCode: 53 }
const pressEsc = async (s) => {
  await s.call('Input.dispatchKeyEvent', { type: 'rawKeyDown', ...ESC })
  await s.call('Input.dispatchKeyEvent', { type: 'keyUp', ...ESC })
}

const siteT = (await pages()).find((t) => t.url.startsWith('http'))
const uiT = (await pages()).find((t) => t.url.startsWith('encrypt://ui/'))
if (!siteT || !uiT) {
  console.log('FAIL  нет вкладки сайта или интерфейса')
  process.exit(1)
}
const site = await connect(siteT)
const ui = await connect(uiT)

// Окно и экран глазами страницы.
const geometry = () =>
  site.evaluate(`({ fs: !!document.fullscreenElement, w: outerWidth, h: outerHeight,
    sw: screen.width, active: document.hasFocus() })`)
const uiVisible = () => ui.evaluate('document.visibilityState === "visible"')
const isWholeScreen = (g) => g && g.w === g.sw

const start = await geometry()
if (!start?.active) {
  console.log('FAIL  окно Encrypt не активно: щёлкните по нему и запустите проверку ещё раз')
  process.exit(1)
}
check(!isWholeScreen(start), 'окно в обычном режиме', `${start.w}×${start.h}`)

// --- Страница во весь экран из обычного окна ---------------------------------
const granted = await site.evaluate(
  `document.documentElement.requestFullscreen().then(() => 'ok', (e) => e.message)`,
)
check(granted === 'ok', 'страница вошла в полноэкранный режим', granted)
const full = await waitFor(async () => {
  const g = await geometry()
  return g?.fs && isWholeScreen(g) ? g : null
})
check(!!full, 'окно развернулось на весь экран вместе со страницей', JSON.stringify(await geometry()))
check(!(await uiVisible()), 'полоса интерфейса спрятана')

await pressEsc(site)
const back = await waitFor(async () => {
  const g = await geometry()
  return g && !g.fs && g.w === start.w && g.h === start.h ? g : null
})
check(!!back, 'короткий Esc вывел страницу и вернул окно в обычный режим', JSON.stringify(await geometry()))
check(!!(await waitFor(uiVisible)), 'полоса интерфейса снова видна')

// --- <dialog> закрывается по Esc, режим не меняется ---------------------------
await site.evaluate(`(() => { const d = document.createElement('dialog'); d.id = 'smoke-dialog';
  d.textContent = 'dialog'; document.body.append(d); d.showModal() })()`)
await pressEsc(site)
await sleep(500)
check(
  (await site.evaluate(`document.getElementById('smoke-dialog')?.open`)) === false,
  '<dialog> закрылся по Esc',
)
check(!isWholeScreen(await geometry()), 'окно осталось в обычном режиме')

// --- Переключение вкладки выводит страницу из полноэкранного режима ----------
// Список вкладок приходит событием TabsChanged после NewTab.
const ids = await ui.evaluate(`new Promise((resolve) => {
  const prev = window.__encryptReceive
  window.__encryptReceive = (e) => { prev(e); if (e.type === 'TabsChanged') { window.__encryptReceive = prev;
    resolve(e.tabs.map((t) => t.id)) } }
  window.encryptIpc.send(JSON.stringify({ type: 'NewTab' }))
  setTimeout(() => resolve(null), 2000)
})`)
const tabs = await waitFor(async () => (await pages()).find((t) => t.url.startsWith('encrypt://newtab')))
check(!!tabs && !!ids, 'открыта вторая вкладка', JSON.stringify(ids))
if (ids) {
  await ui.evaluate(`window.encryptIpc.send(JSON.stringify({ type: 'ActivateTab', id: ${ids[0]} }))`)
  await sleep(500)
  await site.evaluate(`document.documentElement.requestFullscreen()`)
  check(!!(await waitFor(async () => isWholeScreen(await geometry()))), 'страница снова во весь экран')
  await ui.evaluate(`window.encryptIpc.send(JSON.stringify({ type: 'ActivateTab', id: ${ids[1]} }))`)
  // Фоновая вкладка не получает изменения размера: размер окна берём у интерфейса.
  const left = await waitFor(async () => {
    const g = await geometry()
    const w = await ui.evaluate('outerWidth')
    return g && !g.fs && w === start.w ? g : null
  })
  check(!!left, 'переключение вкладки вывело страницу и окно из полноэкранного режима')
  check(!!(await waitFor(uiVisible)), 'полоса интерфейса видна на другой вкладке')
  await ui.evaluate(`window.encryptIpc.send(JSON.stringify({ type: 'CloseTab', id: ${ids[1]} }))`)
}

site.close()
ui.close()
console.log(failures ? `\n${failures} FAIL` : '\nВсё прошло')
process.exit(failures ? 1 : 0)
