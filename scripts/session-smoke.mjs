#!/usr/bin/env node
// Проверка восстановления окон и вкладок (задание 2.1, docs/sessions.md): выход, падение, два
// ранних падения подряд, последнее окно, 50 вкладок. Скрипт сам запускает и завершает свою
// копию, сеть не нужна. Профиль новый.
//
// Запуск:
//   node scripts/session-smoke.mjs 9444 dist/Encrypt.app/Contents/MacOS/Encrypt /tmp/encrypt-session

import { spawn } from 'node:child_process'
import { existsSync } from 'node:fs'
import { createServer } from 'node:http'
import { join } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { check, finish, openUi, pages, port, sleep, uiTargets, waitFor } from './smoke-lib.mjs'

const [path, profile] = process.argv.slice(3)
if (!path || !profile || existsSync(profile)) {
  console.log('Нужны путь к Encrypt и папка нового профиля (её ещё не должно быть)')
  process.exit(2)
}

/** Страницы, которые запросил браузер. */
let requested = []
const server = createServer((request, response) => {
  if (request.url.endsWith('.svg')) {
    response.setHeader('content-type', 'image/svg+xml')
    return response.end('<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><rect width="16" height="16" fill="#c00"/></svg>')
  }
  requested.push(request.url)
  response.setHeader('content-type', 'text/html; charset=utf-8')
  const script = request.url === '/hold' ? '<script>onbeforeunload = (e) => e.preventDefault()</script>' : ''
  response.end(`<!doctype html><title>Страница ${request.url}</title><link rel="icon" href="/icon.svg">${script}`)
}).listen(0, '127.0.0.1')
await new Promise((r) => server.once('listening', r))
const origin = `http://127.0.0.1:${server.address().port}`

let app
let log
async function launch(...args) {
  requested = []
  log = ''
  app = spawn(path, [`--remote-debugging-port=${port}`, '--use-mock-keychain', `--profile-dir=${profile}`, ...args])
  app.exited = new Promise((r) => app.once('exit', (code, signal) => r(signal ?? code)))
  app.stderr.on('data', (data) => (log += data))
  app.stdout.resume()
  await waitFor(() => log.includes('window shown'), 15000)
  await waitFor(async () => (await uiTargets().catch(() => [])).length, 15000)
  // Окна открываются подряд, страницам нужно время, чтобы попросить лишнее.
  await sleep(1500)
}
const exited = (time) => Promise.race([app.exited, sleep(time).then(() => 'не завершился')])
async function crash() {
  app.kill('SIGKILL')
  await app.exited
}
/** Обычный выход: закрывает все окна сразу, как Cmd+Q. */
async function quit() {
  const { webSocketDebuggerUrl } = await (await fetch(`http://127.0.0.1:${port}/json/version`)).json()
  const ws = new WebSocket(webSocketDebuggerUrl)
  await new Promise((r) => (ws.onopen = r))
  ws.send(JSON.stringify({ id: 1, method: 'Browser.close' }))
  return exited(10000)
}
/** Окна: адреса (без origin) по порядку, `*` — активная, `P` — закреплена, `M` — без звука. */
async function windows() {
  const uis = await Promise.all((await uiTargets()).map(openUi))
  const list = await Promise.all(
    uis.map(async (ui) => {
      const { tabs, active } = await ui.tabs()
      const name = (tab) =>
        (tab.url.replace(origin, '') || 'новая') + (tab.id === active ? '*' : '') + (tab.pinned ? 'P' : '') + (tab.muted ? 'M' : '')
      return { ui, tabs, text: tabs.map(name).join(' ') }
    }),
  )
  return list.sort((a, b) => b.tabs.length - a.tabs.length)
}
const texts = async () => (await windows()).map((window) => window.text)
const bounds = (ui) => ui.evaluate('[screenX, screenY, outerWidth]')
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b)

// --- Обычный выход ------------------------------------------------------------------
await launch(`--url=${origin}/1`)
let [first] = await windows()
for (const n of [2, 3, 4]) await first.ui.send({ type: 'NewTab', url: `${origin}/${n}` })
await waitFor(async () => (await first.ui.tabs()).tabs.every((tab) => tab.title.startsWith('Страница') && tab.favicon))
let { tabs } = await first.ui.tabs()
await first.ui.send({ type: 'MoveTab', id: tabs[3].id, index: 0 })
await first.ui.send({ type: 'SetTabMuted', id: tabs[2].id, muted: true })
await first.ui.send({ type: 'ActivateTab', id: tabs[1].id })
await first.ui.send({ type: 'NewWindow' })
await waitFor(async () => (await uiTargets()).length === 2)
const second = (await windows())[1]
await second.ui.send({ type: 'Navigate', url: `${origin}/other` })
await waitFor(async () => (await second.ui.tabs()).tabs[0].title === 'Страница /other')
const expected = ['/4 /1 /2* /3M', '/other*']
check(same(await texts(), expected), 'окна подготовлены', await texts())
const places = await Promise.all((await windows()).map(({ ui }) => bounds(ui)))
// Заголовки сохраняются реже адресов, но выход дописывает всё.
check((await quit()) === 0, 'выход без ошибки')

await launch()
check(same(await texts(), expected), 'после выхода окна и вкладки те же', await texts())
check(same(requested.toSorted(), ['/2', '/other']), 'загружены только активные вкладки', requested)
let restored = await windows()
check(same(await Promise.all(restored.map(({ ui }) => bounds(ui))), places), 'окна на прежних местах', places)
check(
  restored[0].tabs.every((tab) => tab.title === `Страница ${tab.url.replace(origin, '')}` && tab.favicon === `${origin}/icon.svg`),
  'заголовки и значки видны и без загрузки',
)
await restored[0].ui.send({ type: 'ActivateTab', id: restored[0].tabs[0].id })
check(!!(await waitFor(() => requested.includes('/4'))), 'вкладка загружается при переходе на неё')
await restored[0].ui.send({ type: 'CloseTab', id: restored[0].tabs[3].id })
check(!!(await waitFor(async () => same(await texts(), ['/4* /1 /2', '/other*']))), 'незагруженную вкладку можно закрыть', await texts())

// --- Падение ------------------------------------------------------------------------
await sleep(1600)
await crash()
await launch(`--url=${origin}/added`)
check(same(await texts(), ['/4 /1 /2 /added*', '/other*']) || same(await texts(), ['/4* /1 /2', '/other /added*']),
  'после падения всё на месте, --url добавил вкладку', await texts())
check(requested.includes('/added') && requested.length === 2, 'загружены только активные вкладки', requested)
const db = new DatabaseSync(join(profile, 'encrypt.db'))
const visits = Object.fromEntries(db.prepare('SELECT url, visits FROM pages').all().map((row) => [row.url.replace(origin, ''), row.visits]))
check(visits['/4'] === 1 && visits['/other'] === 1, 'восстановление — не новое посещение', visits)
await sleep(700)
const beforeLoop = await texts()

// --- Два ранних падения подряд --------------------------------------------------------
await crash()
await launch()
check(log.includes('tabs are not loaded') && requested.length === 0, 'после двух ранних падений вкладки не загружаются', requested)
const idle = await texts()
check(idle.every((text, i) => text.replace(/ новая\*$/, '') === beforeLoop[i].replace('*', '')), 'но видны в полосе, активна новая вкладка', idle)
restored = await windows()
await restored[0].ui.send({ type: 'ActivateTab', id: restored[0].tabs[1].id })
check(!!(await waitFor(() => requested.length === 1)), 'выбранная вкладка загружается', requested)
await quit()
await launch()
check(!log.includes('tabs are not loaded') && requested.length > 0, 'после обычного выхода вкладки снова загружаются', requested)

// --- Последнее окно -------------------------------------------------------------------
restored = await windows()
const closeAll = async ({ ui, tabs }) => { for (const tab of tabs) await ui.send({ type: 'CloseTab', id: tab.id }) }
await closeAll(restored[0])
await waitFor(async () => (await uiTargets()).length === 1)
restored = await windows()
const { active } = await restored[0].ui.tabs()
for (const tab of restored[0].tabs.filter((tab) => tab.id !== active)) await restored[0].ui.send({ type: 'CloseTab', id: tab.id })
await waitFor(async () => (await restored[0].ui.tabs()).tabs.length === 1)
const [lastWindow] = await texts()
await restored[0].ui.send({ type: 'CloseTab', id: active })
check((await exited(10000)) === 0, 'закрыли последнее окно — браузер вышел')
await launch()
check(same(await texts(), [lastWindow]), 'последнее закрытое окно восстановлено', await texts())
await quit()

// --- Сайт не отпускает ------------------------------------------------------------------
await launch()
let [held] = await windows()
await held.ui.send({ type: 'Navigate', url: `${origin}/hold` })
const target = await waitFor(async () => (await pages()).find((t) => t.url === `${origin}/hold`))
const ws = new WebSocket(target.webSocketDebuggerUrl)
await new Promise((r) => (ws.onopen = r))
let dialogs = 0
ws.onmessage = (m) => JSON.parse(m.data).method === 'Page.javascriptDialogOpening' && dialogs++
const cdp = (method, params = {}) => ws.send(JSON.stringify({ id: 1, method, params }))
cdp('Page.enable')
// Без действия пользователя на странице Chromium вопроса не задаёт.
for (const type of ['mousePressed', 'mouseReleased']) cdp('Input.dispatchMouseEvent', { type, x: 50, y: 50, button: 'left', clickCount: 1 })
await sleep(500)
const only = (await held.ui.tabs()).tabs[0].id
await held.ui.send({ type: 'CloseTab', id: only })
check(!!(await waitFor(() => dialogs === 1)), 'сайт спросил, покинуть ли страницу')
cdp('Page.handleJavaScriptDialog', { accept: false })
await sleep(1000)
check(app.exitCode === null && app.signalCode === null, 'остались на странице, браузер работает')
await held.ui.send({ type: 'NewTab', url: `${origin}/after` })
await waitFor(async () => (await held.ui.tabs()).tabs.length === 2)
await sleep(1500)
await crash()
await launch()
check(same(await texts(), ['/hold /after*']), 'вкладка, открытая после отмены, тоже сохранена', await texts())
await quit()

// --- 50 вкладок -----------------------------------------------------------------------
db.exec('DELETE FROM session_tabs')
const add = db.prepare(`INSERT INTO session_tabs (window, position, url, title, pinned, muted) VALUES (0, ?, ?, ?, 0, 0)`)
for (let n = 0; n < 50; n++) add.run(n, `${origin}/many/${n}`, `Вкладка ${n}`)
db.exec('UPDATE session_windows SET active = 25')
await launch()
const [many] = await windows()
const time = Number(log.match(/window shown in (\d+) ms/)?.[1])
check(many.tabs.length === 50 && many.text.includes('/many/25*'), '50 вкладок восстановлены')
check(same(requested, ['/many/25']), 'загружена одна', requested)
check(time < 1000, 'окно показано меньше чем за секунду', time)
await quit()

server.close()
server.closeAllConnections()
finish()
