#!/usr/bin/env node
// Проверка страницы истории (задание 2.2, docs/ipc.md): список частями, поиск, открытие,
// удаление и обновление соседних окон. Страницы отдаёт сам скрипт, сеть не нужна.
//
// Запуск (профиль новый):
//   dist/Encrypt.app/Contents/MacOS/Encrypt --remote-debugging-port=9444 --use-mock-keychain \
//       --profile-dir=/tmp/encrypt-history-page &
//   node scripts/history-page-smoke.mjs 9444 /tmp/encrypt-history-page

import { createServer } from 'node:http'
import { join } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { check, connect, finish, openUi, pages, sleep, uiTargets, waitFor } from './smoke-lib.mjs'

const server = createServer((request, response) => {
  response.setHeader('content-type', 'text/html; charset=utf-8')
  response.end(`<!doctype html><title>Страница ${request.url}</title>`)
}).listen(0, '127.0.0.1')
await new Promise((r) => server.once('listening', r))
const origin = `http://127.0.0.1:${server.address().port}`

const db = new DatabaseSync(join(process.argv[3] ?? '', 'encrypt.db'), { timeout: 3000 })
const now = Date.now()
const DAY = 86_400_000
const add = (url, site, title, at) => {
  const { id } = db.prepare(`INSERT INTO pages (url, title, site, visits, last_visit) VALUES (?, ?, ?, 1, ?)
    ON CONFLICT (url) DO UPDATE SET visits = visits + 1, last_visit = max(last_visit, excluded.last_visit) RETURNING id`)
    .get(url, title, site, at)
  db.prepare('INSERT INTO visits (page, at) VALUES (?, ?)').run(id, at)
}
db.exec('BEGIN')
for (let i = 0; i < 450; i++) add(`https://many.example/${i}`, 'many.example', `Запись ${i}`, now - 3 * DAY - i * 60_000)
for (const url of ['https://shop.example/', 'https://www.shop.example:8443/cart', 'http://shop.example/old'])
  add(url, 'shop.example', 'Магазин', now - 2 * DAY)
add('https://help.shop.example/', 'help.shop.example', 'Помощь магазина', now - 2 * DAY)
add('https://xss.example/', 'xss.example', '<img src=x onerror="window.hacked=1">Ёлка', now - 2 * DAY)
db.exec('COMMIT')
const urls = () => db.prepare('SELECT url FROM pages').all().map((row) => row.url)
const count = (site) => db.prepare('SELECT count(*) AS n FROM pages WHERE site = ?').get(site).n

const ui = await openUi((await uiTargets())[0])
const historyPages = async () => (await pages()).filter((t) => t.url.startsWith('encrypt://history'))
/** Открывает историю в окне и возвращает её страницу. */
const openHistory = async (window) => {
  const known = (await historyPages()).map((t) => t.id)
  await window.send({ type: 'Navigate', url: 'encrypt://history' })
  const target = await waitFor(async () => (await historyPages()).find((t) => !known.includes(t.id)))
  const page = await connect(target)
  await waitFor(() => page.evaluate(`!!document.querySelector('.library h2')`))
  page.rows = () =>
    page.evaluate(`[...document.querySelectorAll('[data-row] a')].map((a) => [a.querySelector('.title').textContent, a.title])`)
  page.has = async (url) => (await page.rows()).some(([, title]) => title === url)
  page.search = async (text) => {
    await page.evaluate(`(() => { const i = document.querySelector('input[type=search]'); i.value = ${JSON.stringify(text)}
      i.dispatchEvent(new Event('input', { bubbles: true })) })()`)
    await sleep(400)
  }
  page.click = (selector, text = '') =>
    page.evaluate(`[...document.querySelectorAll(${JSON.stringify(selector)})]
      .find((e) => e.textContent.includes(${JSON.stringify(text)}))?.click()`)
  page.text = (selector) => page.evaluate(`document.querySelector(${JSON.stringify(selector)})?.textContent.replace(/\\s+/g, ' ').trim()`)
  page.command = (c) => page.evaluate(`window.encryptHistory.send(${JSON.stringify(JSON.stringify(c))})`)
  return page
}

for (const path of ['/a', '/b']) {
  await ui.send({ type: 'Navigate', url: origin + path })
  await waitFor(() => urls().includes(origin + path))
}
let page = await openHistory(ui)
check((await page.evaluate('document.title')) === 'История', 'история открывается вкладкой')
check((await ui.address()).value === 'encrypt://history' || (await ui.address()).value === '', 'адрес без параметров темы', await ui.address())
const first = await page.rows()
check(first[0][1] === `${origin}/b` && first[1][1] === `${origin}/a`, 'сверху — последние страницы', first.slice(0, 2))
check((await page.text('.day')) === 'Сегодня', 'записи сгруппированы по дням', await page.text('.day'))
check((await page.evaluate(`[...document.querySelectorAll('nav li')].map(el => el.textContent.trim()).join(',')`)) === 'История,Закладки,Загрузки', 'в библиотеке история, закладки и загрузки')
check((await page.evaluate('window.hacked')) === undefined && !(await page.evaluate(`!!document.querySelector('.title img')`)), 'заголовок показан текстом')

// Список приходит частями.
await waitFor(async () => {
  await page.evaluate(`(() => { const v = document.querySelector('.view'); v.scrollTop = v.scrollHeight })()`)
  return page.has('https://many.example/449')
})
check(await page.has('https://many.example/449'), 'долистали до самой старой записи')

await page.search('елка')
check((await page.rows()).length === 1 && (await page.has('https://xss.example/')), 'поиск: регистр и «ё» не важны', await page.rows())
await page.search('нет такого')
check((await page.text('.blank h3')) === 'Ничего не нашлось', 'поиск без результата')
await page.search('')

// Удаление видно и во втором окне.
await ui.send({ type: 'NewWindow' })
const other = await openUi(await waitFor(async () => (await uiTargets()).find((t) => t.id !== ui.id)))
const second = await openHistory(other)
check((await historyPages()).length === 2, 'у каждого окна своя вкладка истории')
await page.evaluate(`document.querySelector('[data-row] a[title="${origin}/a"]').dispatchEvent(new KeyboardEvent('keydown', { key: 'Delete', bubbles: true }))`)
check(!!(await waitFor(async () => !(await page.has(`${origin}/a`)))) && !urls().includes(`${origin}/a`), 'Delete удаляет запись')
check(!!(await waitFor(async () => !(await second.has(`${origin}/a`)))), 'запись пропала и во втором окне')

await page.search('shop.example')
await page.evaluate(`document.querySelector('[data-row] a[title="https://www.shop.example:8443/cart"]').closest('.row').querySelector('.more').click()`)
await sleep(200)
await page.click('button', 'Удалить весь сайт shop.example')
await sleep(200)
check(/страницы shop\.example: с www и без, на любом порту/.test((await page.text('dialog')) ?? ''), 'окно говорит, что именно пропадёт', await page.text('dialog'))
await page.click('dialog .danger')
await waitFor(() => count('shop.example') === 0)
await sleep(300)
check(count('shop.example') === 0 && count('help.shop.example') === 1, 'сайт удалён с www и портом, поддомен остался', await page.rows())
check((await page.rows()).length === 1 && !(await second.has('https://shop.example/')) && (await second.has('https://help.shop.example/')), 'обе страницы это показывают')
await page.search('')

// Очистка промежутка. Соседний день остаётся.
add('https://help.shop.example/', 'help.shop.example', '', now)
await page.click('.bar .btn')
await waitFor(async () => /Будет удалено/.test((await page.text('dialog .note')) ?? ''))
check(/Будет удалено: 2 записи\./.test(await page.text('dialog .note')), 'до очистки видно, сколько пропадёт', await page.text('dialog .note'))
await page.click('dialog .danger')
await waitFor(async () => !(await page.has(`${origin}/b`)))
await sleep(300)
check(!urls().includes(`${origin}/b`) && (await page.has('https://help.shop.example/')) && (await second.has('https://help.shop.example/')), 'удалён только последний час, в обоих окнах')
await page.command({ type: 'RemoveRange' })
await page.command({ type: 'RemoveRange', range: { from: null } })
await sleep(400)
check(count('many.example') === 450, 'команда без границ промежутка ничего не удаляет')

// Открыть можно только сайт.
const amount = async () => (await ui.tabs()).tabs.length
const before = await amount()
for (const url of ['javascript:alert(1)', 'file:///etc/passwd', 'encrypt://settings/', 'encrypt://ui/', 'data:text/html,x', 'about:blank', 'http://u:p@a.example/'])
  for (const newTab of [true, false]) await page.command({ type: 'Open', url, newTab })
await sleep(600)
check((await amount()) === before && (await historyPages()).length === 2, 'из истории открываются только http(s)')
await page.command({ type: 'Open', url: `${origin}/c`, newTab: true })
await waitFor(async () => (await amount()) === before + 1)
const list = await ui.tabs()
check(list.tabs.find((t) => t.id === list.active)?.url === 'encrypt://history' && list.tabs.length === before + 1, 'в новой вкладке: история остаётся открытой')
add(`${origin}/d`, '127.0.0.1', 'Дэ', Date.now())
await page.search('Дэ')
await page.click('[data-row] a')
await waitFor(async () => (await historyPages()).length === 1)
await sleep(300)
const after = await ui.tabs()
check(after.tabs.find((t) => t.id === after.active)?.url === `${origin}/d` && after.tabs.length === before + 1, 'открыть здесь: сайт занимает место истории', after.tabs.map((t) => t.url))

// Всё сразу.
await second.click('.bar .btn')
await sleep(200)
await second.evaluate(`document.querySelector('dialog input[value=all]').click()`)
await sleep(300)
await second.click('dialog .danger')
check(!!(await waitFor(() => urls().length === 0)), 'удалена вся история')
check(!!(await waitFor(async () => (await second.text('.blank h3')) === 'История пуста')), 'страница пуста')

server.close()
server.closeAllConnections()
finish()
