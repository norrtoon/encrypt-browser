#!/usr/bin/env node
// Проверка окраски по значку сайта и переноса вкладок между окнами (задание 1.4,
// docs/tabs.md, docs/windows.md) через Chrome DevTools Protocol. Сеть не нужна: страницы
// отдаёт свой сервер.
//
// Запуск:
//   dist/Encrypt.app/Contents/MacOS/Encrypt --remote-debugging-port=9222 --use-mock-keychain \
//       --profile-dir=/tmp/encrypt-tabs &
//   node scripts/tabs-smoke.mjs 9222

import { createServer } from 'node:http'
import { crc32, deflateSync } from 'node:zlib'
import { check, connect, finish, openUi, pages, sleep, uiTargets, waitFor } from './smoke-lib.mjs'

/** Одноцветный PNG 32×32. */
function png(rgb) {
  const chunk = (type, data) => {
    const body = Buffer.concat([Buffer.from(type), data])
    const out = Buffer.alloc(body.length + 8)
    out.writeUInt32BE(data.length, 0)
    body.copy(out, 4)
    out.writeUInt32BE(crc32(body), body.length + 4)
    return out
  }
  const header = Buffer.from([0, 0, 0, 32, 0, 0, 0, 32, 8, 2, 0, 0, 0])
  const row = Buffer.concat([Buffer.from([0]), Buffer.alloc(96, Buffer.from(rgb))])
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 13, 10, 26, 10]),
    chunk('IHDR', header),
    chunk('IDAT', deflateSync(Buffer.concat(Array(32).fill(row)))),
    chunk('IEND', Buffer.alloc(0)),
  ])
}
const icons = { '/red.png': [220, 40, 30], '/black.png': [0, 0, 0] }
const heads = {
  '/red': '<link rel="icon" href="/red.png">',
  '/red2': '<link rel="icon" href="/red.png">',
  '/black': '<link rel="icon" href="/black.png">',
  '/theme': '<link rel="icon" href="/red.png"><meta name="theme-color" content="#1e2327">',
}
const loads = {}
const server = createServer((request, response) => {
  loads[request.url] = (loads[request.url] ?? 0) + 1
  if (icons[request.url]) return response.writeHead(200, { 'content-type': 'image/png' }).end(png(icons[request.url]))
  if (!heads[request.url]) return response.writeHead(404).end()
  response.writeHead(200, { 'content-type': 'text/html' })
  response.end(`<!doctype html><head>${heads[request.url]}<title>${request.url}</title></head>
    <body style="height:5000px"><input><script>window.instance = Math.random()</script>`)
}).listen(0, '127.0.0.1')
await new Promise((r) => server.once('listening', r))
const site = `http://127.0.0.1:${server.address().port}`

const first = await waitFor(async () => (await uiTargets())[0])
const a = await openUi(first)
const tabOf = async (ui, path) => (await ui.tabs())?.tabs.find((t) => t.url === site + path)
const open = async (path) => {
  await a.send({ type: 'NewTab', url: site + path })
  return waitFor(async () => {
    const tab = await tabOf(a, path)
    return tab?.title === path && !tab.loading ? tab : null
  })
}

// --- Окраска -----------------------------------------------------------------
await open('/red')
const red = await waitFor(async () => (await tabOf(a, '/red')).siteColor)
check(red === '#dc281e', 'нет theme-color — цвет значка', red)
await open('/red2')
check((await waitFor(async () => (await tabOf(a, '/red2')).siteColor)) === red, '  …и на другой странице с тем же значком')
await open('/black')
await open('/theme')
check(
  (await waitFor(async () => (await tabOf(a, '/theme')).siteColor)) === '#1e2327',
  'theme-color важнее значка',
  (await tabOf(a, '/theme')).siteColor,
)
await sleep(500)
check((await tabOf(a, '/black')).siteColor === null, 'чёрный значок окраски не даёт')

// --- Новое окно --------------------------------------------------------------
const moving = (await tabOf(a, '/red')).id
await a.send({ type: 'ActivateTab', id: moving })
const page = await connect((await pages()).find((t) => t.url === `${site}/red`))
await page.evaluate(`document.querySelector('input').value = 'черновик'; scrollTo(0, 700)`)
const state = () =>
  page.evaluate(`JSON.stringify([window.instance, document.querySelector('input').value, scrollY])`)
const before = await state()
const count = (await a.dom()).length
await a.send({ type: 'DropTab', id: moving, x: 400, y: 500 })
const second = await waitFor(async () => (await uiTargets()).find((t) => t.id !== first.id))
check(!!second, 'вытащенная вкладка открывается в новом окне')
const b = await openUi(second)
check(JSON.stringify((await b.dom()).map((t) => t.id)) === JSON.stringify([moving]), '  …одна', await b.dom())
check((await a.dom()).length === count - 1, '  …и из прежнего окна ушла')
check(!!before && (await state()) === before && loads['/red'] === 1, '  …без перезагрузки: ввод и прокрутка на месте', await state())
check(
  await waitFor(() => page.evaluate(`document.visibilityState === 'visible'`)),
  '  …и страница видна',
)

// --- Отказы ------------------------------------------------------------------
await b.send({ type: 'DropTab', id: moving, x: 400, y: 500 })
await b.send({ type: 'DropTab', id: (await a.dom())[0].id, x: 400, y: 500 })
await sleep(700)
check((await uiTargets()).length === 2, 'единственная и чужая вкладка в новое окно не уходят')
check((await a.dom()).length === count - 1, '  …чужая осталась в своём окне')

// --- Полоса другого окна -----------------------------------------------------
// Окна наложены: нужна точка полосы A, которую не закрывает окно B. Она в координатах B.
const place = (ui) => ui.evaluate(`({ x: screenX, y: screenY, w: innerWidth })`)
const [pa, pb] = [await place(a), await place(b)]
const target = await a.evaluate(`(() => {
  const r = document.querySelectorAll('.tab')[1].getBoundingClientRect()
  return { x: r.left + 5, y: r.top + 5 }
})()`)
await b.send({
  type: 'DropTab',
  id: moving,
  x: Math.round(pa.x + target.x - pb.x),
  y: Math.round(pa.y + target.y - pb.y),
})
const merged = await waitFor(async () => {
  const dom = await a.dom()
  return dom.length === count && dom[1].id === moving && dom[1].active ? dom : null
})
check(!!merged, 'вкладка встаёт в полосу другого окна туда, где её отпустили', { pa, pb, dom: await a.dom() })
check(!!(await waitFor(async () => (await uiTargets()).length === 1)), '  …а опустевшее окно закрывается')
check((await state()) === before && loads['/red'] === 1, '  …без перезагрузки', await state())

page.close()
server.close()
server.closeAllConnections()
finish()
