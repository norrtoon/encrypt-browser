#!/usr/bin/env node
// Проверка записи истории (задание 2.1, docs/storage.md): что считается посещением, а что нет.
// Страницы отдаёт сам скрипт, сеть не нужна.
//
// Запуск (профиль новый):
//   dist/Encrypt.app/Contents/MacOS/Encrypt --remote-debugging-port=9444 --use-mock-keychain \
//       --profile-dir=/tmp/encrypt-history &
//   node scripts/history-smoke.mjs 9444 /tmp/encrypt-history

import { createServer } from 'node:http'
import { join } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { check, connect, finish, openUi, pages, sleep, uiTargets, waitFor } from './smoke-lib.mjs'

const server = createServer((request, response) => {
  const path = request.url
  if (path === '/302') return response.writeHead(302, { location: '/after-302' }).end()
  if (path === '/404') response.statusCode = 404
  const script = path === '/js' ? `<script>location.replace('/after-js')</script>` : ''
  response.setHeader('content-type', 'text/html; charset=utf-8')
  response.end(`<!doctype html><title>Страница ${path}</title>${script}`)
}).listen(0, '127.0.0.1')
await new Promise((r) => server.once('listening', r))
const origin = `http://127.0.0.1:${server.address().port}`

const db = new DatabaseSync(join(process.argv[3] ?? '', 'encrypt.db'), { readOnly: true })
/** `{ '/путь': [посещений, заголовок] }` */
const history = () =>
  Object.fromEntries(
    db.prepare('SELECT url, title, visits FROM pages ORDER BY id').all()
      .map((row) => [row.url.replace(origin, ''), [row.visits, row.title]]),
  )
const recorded = (path) => waitFor(() => history()[path], 3000)

const ui = await openUi((await uiTargets())[0])
const active = async () => {
  const { tabs, active } = await ui.tabs()
  return tabs.find((tab) => tab.id === active)
}
const open = async (path, end = path) => {
  await ui.send({ type: 'Navigate', url: origin + path })
  await waitFor(async () => { const tab = await active(); return tab.url === origin + end && !tab.loading })
}
const page = async () => connect((await pages()).find((t) => t.url.startsWith(origin)))
/** Ждём дольше, чем копятся записи. */
const settle = () => sleep(700)

await open('/a')
check((await recorded('/a'))?.[0] === 1, 'страница записана')
check(!!(await waitFor(() => history()['/a'][1] === 'Страница /a')), 'заголовок записан', history()['/a'])
await ui.send({ type: 'Reload' })
await settle()
check(history()['/a'][0] === 1, 'обновление — не посещение')
await open('/b')
await ui.send({ type: 'Back' })
await waitFor(async () => (await active()).url === `${origin}/a`)
await settle()
check(history()['/a'][0] === 1 && history()['/b']?.[0] === 1, '«Назад» — не посещение', history())
await open('/b')
await open('/a')
await settle()
check(history()['/a'][0] === 2, 'открыли снова — посещение', history()['/a'])

await open('/302', '/after-302')
check((await recorded('/after-302'))?.[0] === 1 && !history()['/302'], 'перенаправление сервера: записан только итог')
await open('/js', '/after-js')
check(!!(await recorded('/after-js')), 'перенаправление страницы: итог записан')
await settle()
check(!history()['/js'], 'перенаправление страницы: сама она не записана', Object.keys(history()))

await open('/app')
let app = await page()
await app.evaluate(`history.pushState(null, '', '/app/1'); document.title = 'Первый'`)
check(!!(await waitFor(() => history()['/app/1']?.[1] === 'Первый')), 'переход внутри страницы записан', history()['/app/1'])
await app.evaluate(`history.replaceState(null, '', '/app/2')`)
await settle()
check(history()['/app/2']?.[0] === 1 && !history()['/app/1'] && !!history()['/app'], 'смена адреса страницы заменяет запись', Object.keys(history()))
await app.evaluate(`(async () => { for (let i = 0; i < 30; i++) { document.title = 'Сообщений: ' + i; await new Promise((r) => setTimeout(r, 10)) } })()`)
await settle()
check(history()['/app/2'][0] === 1, 'смена заголовка — не посещение')

const before = JSON.stringify(Object.keys(history()))
await open('/404')
await ui.send({ type: 'Navigate', url: 'http://user:secret@' + origin.slice(7) + '/login' })
await sleep(1000)
await ui.send({ type: 'Navigate', url: 'http://127.0.0.1:9/refused' })
await sleep(1000)
await ui.send({ type: 'NewTab' })
await ui.send({ type: 'NewTab', url: 'encrypt://settings' })
await ui.send({ type: 'NewTab', url: 'about:blank' })
await settle()
const extra = Object.keys(history()).filter((url) => !JSON.parse(before).includes(url))
check(!extra.some((url) => url.includes('secret')), 'логина и пароля в истории нет', extra)
check(!extra.some((url) => /404|refused|encrypt|about/.test(url)), 'ошибки и страницы браузера не записаны', extra)

server.close()
server.closeAllConnections()
finish()
