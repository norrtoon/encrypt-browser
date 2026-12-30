// Новый профиль, только локальный сервер. Аргументы: порт CDP и папка профиля.
import { createServer } from 'node:http'
import { join } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { check, connect, finish, openUi, pages, sleep, uiTargets, waitFor } from './smoke-lib.mjs'

const server = createServer((_req, res) => res.end('<title>Test bookmark</title>')).listen(0, '127.0.0.1')
await new Promise((done) => server.once('listening', done))
const url = `http://127.0.0.1:${server.address().port}/`
const db = new DatabaseSync(join(process.argv[3], 'encrypt.db'), { readOnly: true, timeout: 3000 })
const rows = () => db.prepare('SELECT CAST(id AS TEXT) id, CAST(parent AS TEXT) parent, title, url FROM bookmarks ORDER BY position').all()
const ui = await openUi((await uiTargets())[0])
const target = (prefix) => waitFor(async () => (await pages()).find((p) => p.url.startsWith(prefix)))
const click = (page, selector) => page.evaluate(`document.querySelector('${selector}')?.click()`)
const star = '.address button[aria-label*="заклад"]'
await ui.send({ type: 'Navigate', url })
await waitFor(async () => (await ui.tabs()).tabs.some((t) => t.title === 'Test bookmark'))
await click(ui, star)
check(!!(await waitFor(() => rows()[0]?.url === url)), 'звёздочка сохраняет адрес')
const pop = await connect(await target('about:blank'))
const form = (page) => waitFor(() => page.evaluate("document.visibilityState === 'visible' && !!document.querySelector('input[name=title]')"), 2000)
check(!!(await form(pop)), 'открыт редактор')
check(await pop.evaluate("document.hasFocus() && document.activeElement.name === 'title'"), 'фокус на названии')
const rename = (page, title) => page.evaluate(`(() => {
  const input = document.querySelector('input[name=title]')
  input.value = ${JSON.stringify(title)}
  input.dispatchEvent(new Event('input', { bubbles: true }))
  input.form.requestSubmit()
})()`)
await rename(pop, 'Памятка')
check(!!(await waitFor(() => rows()[0]?.title === 'Памятка', 2000)), 'закладка переименована')
check(await ui.evaluate(`document.querySelector('${star}')?.getAttribute('aria-pressed') === 'true'`), 'звёздочка заполнена')
// Показ списка после формы не должен забирать фокус у адресной строки.
await ui.call('Emulation.setFocusEmulationEnabled', { enabled: true })
await ui.evaluate(`(() => {
  const input = document.querySelector('.address input')
  input.focus()
  input.value = 'Памятка'
  input.dispatchEvent(new Event('input', { bubbles: true }))
})()`)
const listTarget = await waitFor(async () => (await pages()).find((p) => p.url === 'about:blank' && p.id !== pop.id), 3000)
if (listTarget) {
  const list = await connect(listTarget)
  check(!!(await waitFor(() => list.evaluate("document.visibilityState === 'visible' && !!document.querySelector('[role=option]')"), 2000)) && (await ui.address()).focused, 'после редактора фокус остаётся на вводе подсказок')
  list.close()
} else check(false, 'открылось окошко подсказок')
await ui.evaluate('document.activeElement.blur()')
await click(ui, star)
const again = await connect(await target('about:blank'))
check(!!(await form(again)) && rows().length === 1, 'повторный щелчок не создаёт дубль')
await click(again, 'button[type=submit]')
const first = '.bookmarks .items button'
const shown = (title) => waitFor(() => ui.evaluate(`document.querySelector('${first}')?.textContent.trim() === '${title}'`), 2500)
check(!!(await shown('Памятка')), 'название обновилось на панели')
check(await ui.evaluate("document.querySelector('.bookmarks').getBoundingClientRect().bottom <= innerHeight && innerHeight === 113"), 'панель помещается над страницей')
await click(ui, '.bookmarks .all')
const page = await connect(await target('encrypt://bookmarks'))
const visible = (text) => waitFor(() => page.evaluate(`[...document.querySelectorAll('.row .title')].some(el => el.textContent === ${JSON.stringify(text)})`), 2500)
check(!!(await visible('Памятка')), 'менеджер показывает закладку')
await click(page, '.bar button.btn')
await form(page)
await rename(page, 'Чтение')
check(!!(await visible('Чтение')), 'папка создана')
const edit = (edit) => page.evaluate(`window.encryptHistory.send(${JSON.stringify(JSON.stringify({ type: 'EditBookmark', edit }))})`)
const folder = rows().find((row) => !row.url)
const link = rows().find((row) => row.url)
await edit({ kind: 'Save', ...link, parent: folder?.id })
check(!!(await waitFor(() => rows().some((row) => row.parent && row.parent === folder?.id), 2000)), 'перенос в папку')
await page.evaluate(`(() => {
  const input = document.querySelector('input[type=search]')
  input.value = 'памят'
  input.dispatchEvent(new Event('input', { bubbles: true }))
})()`)
check(!!(await visible('Памятка')), 'поиск во вложенных папках')
await page.evaluate(`(() => {
  const input = document.querySelector('input[type=search]')
  input.value = ''
  input.dispatchEvent(new Event('input', { bubbles: true }))
})()`)
await visible('Чтение')
await page.evaluate(`document.querySelector('button[data-main]').dispatchEvent(new KeyboardEvent('keydown', { key: 'Delete', bubbles: true }))`)
check(!!(await waitFor(() => !rows().length, 2000)), 'удаление папки с содержимым')
await click(page, '.undo .toast button')
check(!!(await waitFor(() => rows().length === 2 && rows().some((row) => row.parent === folder?.id), 2000)), 'отмена удаления')
const source = (await ui.tabs()).tabs.find((tab) => tab.url === url)
if (source) await ui.send({ type: 'CloseTab', id: source.id })
await ui.evaluate(`(() => {
  const prev = window.__encryptReceive
  window.__encryptReceive = e => { prev(e); if (e.type === 'Suggestions') window.matches = e.items }
})()`)
await ui.send({ type: 'EditAddress', editing: true })
await ui.send({ type: 'Suggest', request: 77, text: 'Памятка' })
check(!!(await waitFor(() => ui.evaluate("window.matches?.some(m => m.kind === 'bookmark' && m.title === 'Памятка')"), 2500)), 'закладка в подсказках', await ui.evaluate('window.matches'))
await ui.send({ type: 'EditAddress', editing: false })
await edit({ kind: 'Save', id: null, parent: null, title: 'Плохая', url: 'javascript:alert(1)' })
check(!!(await waitFor(() => page.evaluate("!!document.querySelector('[role=alert]')"), 2000)) && rows().length === 2, 'ядро отклоняет опасный адрес')
for (let i = 0; i < 24; i++) {
  await edit({ kind: 'Save', id: null, parent: null, title: 'Длинное название ' + i, url: url + i })
}
await waitFor(() => ui.evaluate("!!document.querySelector('.bookmarks button[aria-label*=вправо]')"))
await click(ui, '.bookmarks button[aria-label*=вправо]')
check(!!(await waitFor(() => ui.evaluate("document.querySelector('.bookmarks .viewport').scrollLeft > 0"))), 'прокрутка длинной панели')
await click(ui, '.bookmarks button[aria-label*=влево]')
await click(page, 'nav li:first-child button')
check(!!(await target('encrypt://history')), 'переход из закладок в историю')
await click(ui, 'button[aria-label="Загрузки"]')
const downloads = await connect(await target('encrypt://downloads'))
check(!!(await waitFor(() => downloads.evaluate("!!document.querySelector('.bar button.btn')"))), 'кнопка загрузок открывает раздел с переходом в Finder')
downloads.close()
await click(ui, 'button[aria-label="История"]')
const active = (url) => waitFor(async () => {
  const state = await ui.tabs()
  return state.tabs.some((tab) => tab.id === state.active && tab.url === url)
})
check(!!(await active('encrypt://history')), 'кнопка истории')
await click(ui, first)
check(!!(await shown('Памятка')), 'вход в папку на панели')
await click(ui, '.bookmarks .parent')
check(!!(await shown('Чтение')), 'выход из папки')
await click(ui, first)
await click(ui, first)
check(!!(await active(url)), 'переход по закладке с панели')
server.close()
db.close()
finish()
