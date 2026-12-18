#!/usr/bin/env node
// Проверка полноэкранного режима и Esc (docs/fullscreen.md) через Chrome DevTools
// Protocol. Без зависимостей: Node ≥ 22 (встроенный WebSocket).
//
// Запуск (окно на время проверки выходит на передний план: Fullscreen API работает
// только в активном окне):
//   dist/Encrypt.app/Contents/MacOS/Encrypt --remote-debugging-port=9222 \
//       --profile-dir=/tmp/encrypt-smoke &
//   node scripts/fullscreen-smoke.mjs 9222
//
// Не проверяет (нужны настоящие клавиши и мышь): меню «Вид», Cmd+Ctrl+F, Fn+F,
// зелёную кнопку, подсказку Chrome. Сеть нужна: страница example.com.

const port = Number(process.argv[2] ?? 9222)
const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
const json = (p) => fetch(`http://127.0.0.1:${port}${p}`).then((r) => r.json())

function connect(url) {
  const ws = new WebSocket(url)
  let id = 0
  const pending = new Map()
  ws.onmessage = (m) => {
    const d = JSON.parse(m.data)
    if (pending.has(d.id)) {
      pending.get(d.id)(d)
      pending.delete(d.id)
    }
  }
  const ready = new Promise((r) => (ws.onopen = r))
  const call = (method, params = {}) =>
    new Promise((r) => {
      const i = ++id
      pending.set(i, r)
      ws.send(JSON.stringify({ id: i, method, params }))
    })
  return { ready, call, close: () => ws.close() }
}

const version = await json('/json/version')
const browser = connect(version.webSocketDebuggerUrl)
await browser.ready
const pages = await json('/json/list')
const sitePage = pages.find((t) => t.type === 'page' && t.url.startsWith('http'))
const uiPage = pages.find((t) => t.type === 'page' && t.url.startsWith('encrypt://ui'))
if (!sitePage || !uiPage) throw new Error('нет вкладки сайта или интерфейса')
const site = connect(sitePage.webSocketDebuggerUrl)
const ui = connect(uiPage.webSocketDebuggerUrl)
await site.ready
await ui.ready

const win = (await browser.call('Browser.getWindowForTarget', { targetId: sitePage.id })).result.windowId
const state = async () => (await browser.call('Browser.getWindowBounds', { windowId: win })).result.bounds.windowState
const evaluate = async (t, expression, userGesture = false) =>
  (await t.call('Runtime.evaluate', { expression, userGesture, awaitPromise: true, returnByValue: true })).result?.result?.value
const setState = async (s) => {
  await browser.call('Browser.setWindowBounds', { windowId: win, bounds: { windowState: s } })
  await sleep(1500)
}
const ESC = { key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27, nativeVirtualKeyCode: 53 }
const escPress = async () => {
  await site.call('Input.dispatchKeyEvent', { type: 'rawKeyDown', ...ESC })
  await site.call('Input.dispatchKeyEvent', { type: 'keyUp', ...ESC })
  await sleep(1500)
}
// Удержание: нажатие, автоповторы ~1,8 с, отпускание.
const escHold = async () => {
  await site.call('Input.dispatchKeyEvent', { type: 'rawKeyDown', ...ESC })
  for (let i = 0; i < 12; i++) {
    await sleep(150)
    await site.call('Input.dispatchKeyEvent', { type: 'rawKeyDown', ...ESC, autoRepeat: true })
  }
  await site.call('Input.dispatchKeyEvent', { type: 'keyUp', ...ESC })
  await sleep(1500)
}
const requestFullscreen = async () => {
  await site.call('Page.bringToFront')
  await sleep(500)
  const r = await evaluate(site, `document.documentElement.requestFullscreen().then(() => true, (e) => String(e))`, true)
  await sleep(2000)
  return r
}
const uiVisible = async () => (await evaluate(ui, 'document.visibilityState')) === 'visible'

let fails = 0
const check = (ok, name, detail = '') => {
  if (!ok) fails++
  console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}${detail !== '' ? `  (${detail})` : ''}`)
}

// 1. Полноэкранное окно: короткий Esc отдаётся странице, удержание выходит.
await setState('normal')
await setState('fullscreen')
check((await state()) === 'fullscreen', 'окно вошло в полноэкранный режим')
await escPress()
check((await state()) === 'fullscreen', 'короткий Esc не выводит окно', await state())
await escHold()
check((await state()) === 'normal', 'удержание Esc выводит окно', await state())

// 2. Модальный <dialog>: короткий Esc закрывает только его.
await setState('fullscreen')
await evaluate(site, `(() => { const d = document.createElement('dialog'); d.id = 'dlg'; document.body.append(d); d.showModal(); return d.open })()`)
await escPress()
check((await evaluate(site, 'document.getElementById("dlg").open')) === false, '<dialog> закрылся по Esc')
check((await state()) === 'fullscreen', 'окно осталось в полноэкранном режиме', await state())
await setState('normal')
await site.call('Page.reload')
await sleep(2000)

// 3. Видео из обычного окна: полоса интерфейса спрятана, Esc выводит видео и окно.
check((await requestFullscreen()) === true, 'страница вошла в полноэкранный режим')
check((await state()) === 'fullscreen', 'окно в полноэкранном режиме', await state())
check(!(await uiVisible()), 'полоса интерфейса спрятана', await evaluate(ui, 'document.visibilityState'))
await escPress()
check((await evaluate(site, '!!document.fullscreenElement')) === false, 'Esc вывел страницу')
check((await state()) === 'normal', 'окно вернулось в обычный режим', await state())
check(await uiVisible(), 'полоса интерфейса снова видна', await evaluate(ui, 'document.visibilityState'))

// 4. Видео поверх полноэкранного окна: Esc выводит только видео.
await setState('fullscreen')
check((await requestFullscreen()) === true, 'страница вошла в полноэкранный режим поверх окна')
await escPress()
await sleep(1500)
check((await evaluate(site, '!!document.fullscreenElement')) === false, 'Esc вывел страницу')
check((await state()) === 'fullscreen', 'окно осталось в полноэкранном режиме', await state())
check(await uiVisible(), 'полоса интерфейса снова видна', await evaluate(ui, 'document.visibilityState'))
await setState('normal')

console.log(fails ? `\n${fails} FAIL` : '\nВсё прошло')
browser.close()
site.close()
ui.close()
process.exitCode = fails ? 1 : 0
