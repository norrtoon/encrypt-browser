#!/usr/bin/env node
// Проверка Esc и полноэкранного режима (docs/fullscreen.md) через Chrome DevTools
// Protocol. Без зависимостей: Node ≥ 22 (встроенный WebSocket).
//
// Запуск (окно на время проверки выходит на передний план: Fullscreen API работает
// только в активном окне):
//   dist/Encrypt.app/Contents/MacOS/Encrypt --remote-debugging-port=9222 \
//       --profile-dir=/tmp/encrypt-smoke &
//   node scripts/fullscreen-smoke.mjs 9222
//
// Не проверяет (нужны настоящие клавиши и мышь): меню «Вид», Cmd+Ctrl+F, Fn+F,
// зелёную кнопку. Сеть нужна: страница example.com.

const port = Number(process.argv[2] ?? 9222)
const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
const json = (p) => fetch(`http://127.0.0.1:${port}${p}`).then((r) => r.json())

function connect(url) {
  const ws = new WebSocket(url)
  let id = 0
  const pending = new Map()
  ws.onmessage = (m) => {
    const d = JSON.parse(m.data)
    if (pending.has(d.id)) { pending.get(d.id)(d); pending.delete(d.id) }
  }
  const ready = new Promise((r) => (ws.onopen = r))
  const call = (method, params = {}) => new Promise((r) => { const i = ++id; pending.set(i, r); ws.send(JSON.stringify({ id: i, method, params })) })
  return { ready, call, close: () => ws.close() }
}

const version = await json('/json/version')
const browser = connect(version.webSocketDebuggerUrl); await browser.ready
let pages = await json('/json/list')
const sitePage = pages.find((t) => t.type === 'page' && t.url.startsWith('http'))
if (!sitePage) throw new Error('нет вкладки сайта')
const uiPage = pages.find((t) => t.type === 'page' && t.url.startsWith('encrypt://ui'))
const site = connect(sitePage.webSocketDebuggerUrl); await site.ready
const ui = connect(uiPage.webSocketDebuggerUrl); await ui.ready
const win = (await browser.call('Browser.getWindowForTarget', { targetId: sitePage.id })).result.windowId
const state = async () => (await browser.call('Browser.getWindowBounds', { windowId: win })).result.bounds.windowState
const evaluate = async (t, expression, userGesture = false) => (await t.call('Runtime.evaluate', { expression, userGesture, awaitPromise: true, returnByValue: true })).result?.result?.value
const setState = async (s) => { await browser.call('Browser.setWindowBounds', { windowId: win, bounds: { windowState: s } }); await sleep(1500) }
const esc = async (t) => {
  await t.call('Input.dispatchKeyEvent', { type: 'rawKeyDown', key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27, nativeVirtualKeyCode: 53 })
  await t.call('Input.dispatchKeyEvent', { type: 'keyUp', key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27, nativeVirtualKeyCode: 53 })
  await sleep(1500)
}
let fails = 0
const check = (ok, name, detail = '') => { if (!ok) fails++; console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}${detail ? `  (${detail})` : ''}`) }

await ui.call('Runtime.enable')
const hintText = () => evaluate(ui, `document.querySelector('.hint')?.textContent ?? ''`)

// 1. Обычная страница: Esc выходит.
await setState('fullscreen')
check((await state()) === 'fullscreen', 'окно вошло в полноэкранный режим')
await sleep(100)
const hintMounted = await evaluate(ui, `!!document.querySelector('.hint')`)
if (hintMounted) check((await hintText()).includes('Esc'), 'подсказка показана', await hintText())
else console.log('INFO  своя подсказка не подключена (docs/fullscreen.md)')
await sleep(2600)
if (hintMounted) check(!(await hintText()), 'подсказка скрылась через ~2,5 с')
await esc(site)
check((await state()) === 'normal', 'Esc на обычной странице → выход', await state())

// 2. Страница перехватывает Escape.
await evaluate(site, `window.__esc = 0; addEventListener('keydown', (e) => { if (e.key === 'Escape') { e.preventDefault(); window.__esc++ } }, { capture: true, once: false }); true`)
await setState('fullscreen')
await esc(site)
check((await state()) === 'fullscreen', 'страница перехватила Escape → окно осталось', await state())
check((await evaluate(site, 'window.__esc')) === 1, 'страница получила Escape')
await site.call('Page.reload'); await sleep(2000)

// 3. Полноэкранное видео/элемент внутри системного полноэкранного режима.
await site.call('Page.bringToFront'); await sleep(500)
const entered = await evaluate(site, `document.documentElement.requestFullscreen().then(() => true, (e) => String(e))`, true)
await sleep(1500)
check(entered === true, 'элемент вошёл в полноэкранный режим', String(entered))
check((await evaluate(site, '!!document.fullscreenElement')) === true, 'document.fullscreenElement есть')
await esc(site)
check((await evaluate(site, '!!document.fullscreenElement')) === false, 'Esc вывел элемент из полноэкранного режима')
await sleep(2000)
check((await state()) === 'fullscreen', 'окно осталось в полноэкранном режиме (через 3,5 с)', await state())

// 4. Адресная строка (настоящий клик и ввод).
{
  const b = JSON.parse(await evaluate(ui, `JSON.stringify(document.querySelector('.address').getBoundingClientRect())`))
  const x = b.x + 40, y = b.y + b.height / 2
  await ui.call('Input.dispatchMouseEvent', { type: 'mousePressed', x, y, button: 'left', clickCount: 1 })
  await ui.call('Input.dispatchMouseEvent', { type: 'mouseReleased', x, y, button: 'left', clickCount: 1 })
  await sleep(300)
  await ui.call('Input.insertText', { text: 'abc' })
  await sleep(200)
  await esc(ui)
  await sleep(1500)
  check((await state()) === 'fullscreen', 'Esc в адресной строке → окно осталось', await state())
  check(!(await evaluate(ui, `document.activeElement?.className ?? ''`)).includes('address'), 'адресная строка потеряла фокус')
  const v = await evaluate(ui, `document.querySelector('.address').value`)
  check(!v.includes('abc'), 'ввод отменён', v)
}

// 5. Esc в UI вне адресной строки → выход.
await esc(ui)
check((await state()) === 'normal', 'Esc в панели вне адресной строки → выход', await state())

// 6. Полноэкранный элемент из обычного окна: подсказки нет, Esc выводит и элемент, и окно.
await site.call('Page.reload'); await sleep(2000)
await site.call('Page.bringToFront'); await sleep(500)
await evaluate(site, `document.documentElement.requestFullscreen().then(() => true, (e) => String(e))`, true)
await sleep(2000)
check((await state()) === 'fullscreen', 'элемент из обычного окна → окно в полноэкранном режиме', await state())
if (hintMounted) check(!(await hintText()), 'для полноэкранного элемента подсказки нет', await hintText())
await esc(site)
await sleep(1500)
check((await evaluate(site, '!!document.fullscreenElement')) === false, 'Esc вывел элемент')
check((await state()) === 'normal', 'окно вернулось в обычный режим', await state())

// 7. Известное ограничение (docs/fullscreen.md): модальный <dialog> закрывается по Esc,
//    но Chromium отдаёт этот keydown как необработанный, и окно тоже выходит.
await setState('fullscreen')
await evaluate(site, `(() => { const d = document.createElement('dialog'); d.id = 'dlg'; document.body.append(d); d.showModal(); return d.open })()`)
await esc(site)
console.log(`INFO  <dialog> + Esc: диалог ${(await evaluate(site, 'document.getElementById("dlg").open')) ? 'открыт' : 'закрыт'}, окно ${await state()} (ожидаемо normal, см. docs/fullscreen.md)`)
await setState('normal')

// 8. Esc без полноэкранного режима ничего не делает.
await esc(site)
check((await state()) === 'normal', 'Esc в обычном окне → без изменений')

console.log(fails ? `\n${fails} FAIL` : '\nВсё прошло')
browser.close(); site.close(); ui.close()
process.exitCode = fails ? 1 : 0
