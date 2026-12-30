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
const star = '.address button[aria-label*="заклад"]'
await ui.send({ type: 'Navigate', url })
await waitFor(async () => (await ui.tabs()).tabs.some((t) => t.title === 'Test bookmark'))
const press = async (page,selector,button='left') => {
  const point = await page.evaluate(`(() => {
    const box = document.querySelector('${selector}')?.getBoundingClientRect()
    return box && {x:box.x+box.width/2,y:box.y+box.height/2}
  })()`)
  if (!point) return false
  for (const type of ['mouseMoved','mousePressed','mouseReleased'])
    await page.call('Input.dispatchMouseEvent',{type, ...point, button,clickCount:1})
  return true
}
await ui.evaluate(`(() => {
  const receive=window.__encryptReceive
  window.trace=[]
  window.__encryptReceive=e=>{trace.push(e.type);receive(e)}
})()`)
const hover = await ui.evaluate(`(() => {
  const rect = document.querySelector('${star}').getBoundingClientRect()
  return { x: rect.x + rect.width / 2, y: rect.y + rect.height / 2 }
})()`)
await ui.call('Input.dispatchMouseEvent', { type: 'mouseMoved', ...hover })
const popup = await connect(await target('about:blank'))
check(!rows().length && await popup.evaluate("!document.querySelector('form') && !document.hasFocus()"),
  'наведение не добавляет закладку и не забирает фокус')
await press(ui,star)
const visible = (page, selector) => page.evaluate(`document.visibilityState === 'visible' && !!document.querySelector('${selector}')`)
check(!!await waitFor(() => visible(popup,'form'), 1500), 'редактор после добавления')
await press(popup,'button[type=submit]')
const hidden = () => popup.evaluate("!document.querySelector('form,[role=menuitem]')")
await waitFor(hidden, 1500)
await press(ui,'.bookmarks .items button')
await waitFor(async () => (await ui.tabs()).tabs.every(t => !t.loading), 1500)
await press(ui,star)
await waitFor(() => visible(popup,'form'), 1500)
// Убеждаемся, что событие blur не закрыло редактор сразу после показа.
await sleep(200)
check(await visible(popup,'form') && await ui.evaluate("!trace.includes('PopupHidden')"), 'повторное открытие без скрытия', await ui.evaluate('trace'))
check(await ui.evaluate("trace.filter(t => t === 'BookmarkEditor').length === 1 && trace.filter(t => t === 'Bookmarks').length === 1"),
  'без повторной записи и запроса редактора')
check(await press(popup,'button[type=button]') && !!await waitFor(()=>!rows().length,1500), 'удаление кнопкой')
for (let i = 0; i < 3; i++) {
  await waitFor(() => ui.evaluate("!document.querySelector('.bookmarks .items button')"), 1500)
  await press(ui, star)
  const added = await waitFor(() => visible(popup, 'form'), 1500)
  await press(popup, 'button[type=submit]')
  await waitFor(hidden, 1500)
  await press(ui, star)
  const reopened = await waitFor(() => visible(popup, 'form'), 1500)
  await press(popup, 'button[type=button]')
  check(added && reopened && !!await waitFor(() => !rows().length, 1500), 'быстрое добавление и удаление ' + (i+1))
}
await waitFor(() => ui.evaluate("!document.querySelector('.bookmarks .items button')"), 1500)
await press(ui,star)
await waitFor(()=>visible(popup,'form'))
await press(popup,'button[type=submit]')
await waitFor(()=>rows().length === 1)
await ui.send({ type:'NewTab', url:url+'other' })
await waitFor(async () => (await ui.tabs()).tabs.some(t=>t.url===url+'other'))
const rightClick = async () => {
  await press(ui,'.bookmarks .items button','right')
  return !!await waitFor(() => visible(popup,'[role=menuitem]'), 1500)
}
check(await rightClick(), 'ПКМ по закладке другого сайта')
await press(popup,'[role=menuitem]:nth-of-type(3)')
check(!!await waitFor(()=>visible(popup,'input[name=url]'),1500), 'редактор адреса и папки из меню')
await popup.evaluate(`(() => {
  const title = document.querySelector('input[name=title]')
  if (!title) return
  title.value = 'Проверка'
  title.dispatchEvent(new Event('input', { bubbles:true }))
})()`)
await press(popup,'button[type=submit]')
check(!!await waitFor(()=>rows()[0]?.title==='Проверка',1500), 'переименование из меню')
check(await rightClick(), 'повторный ПКМ')
await press(popup,'button.danger')
check(!!await waitFor(()=>!rows().length,1500), 'удаление из меню')
finish()
