#!/usr/bin/env node
// Проверка подсказок адресной строки (задание 2.2, docs/suggestions.md): история, вкладки
// другого окна, клавиши, закрытие, удаление из истории. Страницы отдаёт сам скрипт, сеть не нужна.
//
// Запуск (профиль новый):
//   dist/Encrypt.app/Contents/MacOS/Encrypt --remote-debugging-port=9444 --use-mock-keychain \
//       --profile-dir=/tmp/encrypt-suggest &
//   node scripts/suggest-smoke.mjs 9444 /tmp/encrypt-suggest

import { createServer } from 'node:http'
import { join } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { check, connect, finish, openUi, pages, sleep, uiTargets, waitFor } from './smoke-lib.mjs'

const NAMES = { '/pies': 'Пироги с капустой', '/bread': 'Хлеб на закваске', '/soup': 'Пирожковый суп', '/x': '<img src=x onerror="opener.hacked=1"> пирог' }
const server = createServer((request, response) => {
  response.setHeader('content-type', 'text/html; charset=utf-8')
  const title = (NAMES[request.url] ?? request.url).replaceAll('<', '&lt;')
  response.end(`<!doctype html><title>${title}</title><input id="field">`)
}).listen(0, '127.0.0.1')
await new Promise((r) => server.once('listening', r))
const origin = `http://127.0.0.1:${server.address().port}`
const db = new DatabaseSync(join(process.argv[3] ?? '', 'encrypt.db'), { readOnly: true, timeout: 3000 })
const title = (path) => db.prepare('SELECT title FROM pages WHERE url = ?').get(origin + path)?.title

const ui = await openUi((await uiTargets())[0])
const tools = (ui) => {
  ui.enter = (text) =>
    ui.evaluate(`(() => { const i = document.querySelector('.address input'); i.focus(); i.value = ${JSON.stringify(text)}
      i.dispatchEvent(new Event('input', { bubbles: true })) })()`)
  ui.press = (key, more = {}) =>
    ui.evaluate(`document.querySelector('.address input').dispatchEvent(new KeyboardEvent('keydown',
      { key: '${key}', bubbles: true, cancelable: true, ...${JSON.stringify(more)} }))`)
  ui.spoken = () => ui.evaluate(`document.querySelector('.address [role=status]').textContent`)
  ui.active = async () => {
    const { tabs, active } = await ui.tabs()
    return tabs.find((tab) => tab.id === active)
  }
  return ui
}
tools(ui)
// Фокус вьюшки сейчас на странице, а без него событий focus и blur нет.
await ui.call('Emulation.setFocusEmulationEnabled', { enabled: true })
const popups = async () => (await pages()).filter((t) => t.url === 'about:blank')
/** Видимый список; `null` — закрыт. */
const list = async () => {
  for (const target of await popups()) {
    const page = await connect(target)
    const rows = await page.evaluate(`document.visibilityState === 'visible' ? [...document.querySelectorAll('li')].map((li) => ({
      title: li.querySelector('.title').textContent, kind: li.querySelector('.kind')?.textContent.trim() ?? '',
      selected: li.getAttribute('aria-selected') === 'true' })) : null`)
    page.close()
    if (rows?.length) return rows
  }
  return null
}
const shown = (test = () => true) => waitFor(async () => { const rows = await list(); return rows && test(rows) ? rows : null }, 4000)
const closed = () => waitFor(async () => !(await list()), 3000)

check(!(await popups()).length, 'пока не печатали, окошка нет')
for (const path of Object.keys(NAMES)) {
  await ui.send({ type: 'Navigate', url: origin + path })
  await waitFor(() => title(path) === NAMES[path])
}
await ui.send({ type: 'Navigate', url: `${origin}/start` })
await waitFor(async () => (await ui.active()).url === `${origin}/start`)
// История читается, когда приходит фокус. На новой вкладке он уже был в адресной строке.
await ui.evaluate(`document.activeElement.blur()`)

const start = await connect(await waitFor(async () => (await pages()).find((t) => t.url === `${origin}/start`)))
await start.evaluate(`(() => {
  window.stayedVisible = document.visibilityState === 'visible'
  document.addEventListener('visibilitychange', () => { window.stayedVisible = false })
})()`)
await ui.enter('пиро')
let rows = await shown()
check(rows?.length === 3 && !rows.some((row) => row.title.includes('Хлеб')), 'история: подходящие страницы', rows)
check(rows?.every((row) => !row.selected), 'ни одна строка не выбрана заранее')
check((await ui.evaluate('window.hacked')) === undefined && rows?.some((row) => row.title.includes('<img')), 'заголовок показан текстом')
check((await ui.address()).focused, 'фокус остался в адресной строке')
{
  const page = await connect((await popups())[0])
  const bridges = await page.evaluate('[window.encryptIpc, window.encryptSettings, window.encryptHistory].every((b) => b === undefined)')
  check(bridges === true, 'у окошка своего моста нет')
  await page.evaluate(`location.href = 'https://example.com/'`)
  await sleep(300)
  check((await page.evaluate('location.href')) === 'about:blank', 'окошко никуда не переходит')
  page.close()
}

await ui.press('ArrowDown')
await ui.press('ArrowDown')
await sleep(100)
rows = await list()
check(rows?.findIndex((row) => row.selected) === 1, 'стрелка выбирает строку')
check((await ui.spoken()) === `${rows?.[1].title}, из истории, 2 из 3`, 'выбранное читается вслух', await ui.spoken())
await ui.press('Escape')
check(!!(await closed()), 'Esc закрывает список')
let address = await ui.address()
check(address.focused && address.value === 'пиро', 'набранное после первого Esc осталось', address)
await ui.press('Escape')
address = await ui.address()
check(!address.focused && address.value === `${origin}/start`, 'второй Esc возвращает адрес', address)

await ui.enter('капуст')
await shown((rows) => rows.length === 1)
check((await start.evaluate('window.stayedVisible')) === true, 'первый и повторный показ не скрывают и не перезагружают страницу')
start.close()
await ui.press('ArrowDown')
await ui.press('Enter')
check(!!(await waitFor(async () => (await ui.active()).url === `${origin}/pies`)), 'Enter открывает выбранное')
check(!!(await closed()), 'список после этого закрыт')

await ui.enter('пиро')
await shown()
// Адрес отличается от подсказки, чтобы заметить случайный выбор первой строки.
await ui.enter(`${origin}/bre`)
check(!!(await shown((rows) => rows.length === 1 && rows[0].title === NAMES['/bread'] && !rows[0].selected)), 'перед Enter предложен другой адрес')
await ui.press('Enter')
check(!!(await waitFor(async () => (await ui.active()).url === `${origin}/bre`)), 'без выбора Enter открывает набранное')
check(!!(await closed()), 'и закрывает список')

await ui.enter('нетакого')
await sleep(300)
check(!(await list()), 'нет совпадений — нет списка')
await ui.enter('пиро')
await shown()
await ui.evaluate(`document.activeElement.blur()`)
check(!!(await closed()), 'ушёл фокус — список закрыт')

// Мышь.
await ui.enter('суп')
await shown((rows) => rows.length === 1)
{
  const page = await connect((await popups())[0])
  const at = await page.evaluate(`(() => { const r = document.querySelector('li').getBoundingClientRect(); return { x: r.x + 40, y: r.y + r.height / 2 } })()`)
  for (const type of ['mousePressed', 'mouseReleased'])
    await page.call('Input.dispatchMouseEvent', { type, ...at, button: 'left', clickCount: 1 })
  page.close()
}
check(!!(await waitFor(async () => (await ui.active()).url === `${origin}/soup`)), 'щелчок открывает строку')
check(!!(await closed()), 'и закрывает список')
await ui.send({ type: 'Navigate', url: `${origin}/start` })
await waitFor(async () => (await ui.active()).url === `${origin}/start`)
await ui.evaluate(`document.activeElement.blur()`)

// Вкладка другого окна.
await ui.send({ type: 'NewWindow' })
const other = tools(await openUi(await waitFor(async () => (await uiTargets()).find((t) => t.id !== ui.id))))
await other.send({ type: 'Navigate', url: `${origin}/bread` })
await waitFor(async () => (await other.active()).title === NAMES['/bread'])
await ui.enter('хлеб')
rows = await shown((rows) => rows[0].kind.includes('Перейти'))
check(rows?.length === 1, 'открытая вкладка другого окна', rows)
const before = (await ui.tabs()).tabs.length
// Фокус бывает только в одном окне: новая вкладка заберёт его себе.
await ui.evaluate(`document.activeElement.blur()`)
await closed()
await other.send({ type: 'NewTab' })
await sleep(300)
await ui.enter('хлеб')
await shown()
await ui.press('ArrowDown')
await ui.press('Enter')
check(!!(await waitFor(async () => (await other.active()).title === NAMES['/bread'])), 'переход на вкладку в её окне')
check((await ui.tabs()).tabs.length === before && (await ui.active()).url === `${origin}/start`, 'в своём окне ничего не изменилось')

// Смена вкладки закрывает список.
await ui.enter('пиро')
await shown()
await ui.send({ type: 'NewTab' })
check(!!(await closed()), 'сменилась вкладка — список закрыт')

// Удалённое из истории пропадает из открытого списка.
await other.send({ type: 'Navigate', url: 'encrypt://history' })
const history = await connect(await waitFor(async () => (await pages()).find((t) => t.url.startsWith('encrypt://history'))))
await waitFor(() => history.evaluate(`!!document.querySelector('.library h2')`))
await ui.enter('пиро')
check((await shown())?.length === 3, 'до удаления — три страницы')
const id = db.prepare('SELECT visits.id FROM visits JOIN pages ON pages.id = page WHERE url = ?').get(`${origin}/soup`).id
await history.evaluate(`window.encryptHistory.send(JSON.stringify({ type: 'Remove', id: ${id} }))`)
rows = await shown((rows) => rows.length === 2)
check(!!rows && !rows.some((row) => row.title.includes('суп')), 'удалённая страница пропала из открытого списка', rows)
await history.evaluate(`window.encryptHistory.send(JSON.stringify({ type: 'RemoveRange', range: { from: null, to: null } }))`)
check(!!(await closed()), 'история очищена — список пуст и закрыт')

// Интерфейс не открывает окон с адресом.
const amount = (await pages()).length
await ui.evaluate(`[window.open('https://example.com/', '_blank', 'popup'), window.open('encrypt://ui/index.html')].length`)
await sleep(500)
check((await pages()).length === amount, 'других окон интерфейс не открывает')
check((await popups()).length <= 2, 'окошко у окна одно', (await popups()).length)

server.close()
server.closeAllConnections()
finish()
