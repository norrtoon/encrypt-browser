// Порт CDP и временный HOME браузера с пустой папкой Downloads. Только локальный сервер.
import { createServer } from 'node:http'
import { existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { check, connect, finish, openUi, pages, uiTargets, waitFor } from './smoke-lib.mjs'

const dir = join(process.argv[3], 'Downloads')
const server = createServer((req, res) => {
  if (req.url === '/') return res.end('<title>Download test</title>')
  if (req.url === '/favicon.ico') return res.writeHead(404).end()
  const name = req.url.slice(1)
  res.setHeader('Content-Disposition', 'attachment; filename="' + name + '"')
  res.setHeader('Content-Type', 'application/octet-stream')
  if (name !== 'slow.txt') return res.end('encrypt-test')
  res.setHeader('Content-Length', 1024 * 1024)
  let sent = 0
  const timer = setInterval(() => {
    res.write(Buffer.alloc(16384))
    if (++sent === 64) res.end()
  }, 100)
  res.on('close', () => clearInterval(timer))
}).listen(0, '127.0.0.1')
await new Promise((resolve) => server.once('listening', resolve))
const url = 'http://127.0.0.1:' + server.address().port + '/'
const ui = await openUi((await uiTargets())[0])
await ui.evaluate(`(() => {
  const prev = window.__encryptReceive
  window.__encryptReceive = e => {prev(e); if (e.type === 'Downloads') window.rows = e.items}
})()`)
await ui.send({ type: 'Navigate', url })
const target = (prefix) => waitFor(async () => (await pages()).find(p => p.url.startsWith(prefix)))
const site = await connect(await target(url))
const download = name => site.evaluate(`(() => {const a=document.createElement('a'); a.href='/${name}'; a.click()})()`)
const click = (page, selector) => page.evaluate(`document.querySelector('${selector}')?.click()`)
const rows = () => ui.evaluate('window.rows || []')
const has = async (state, name) => {
  const found = await waitFor(async () => (await rows()).find(r => r.state === state && r.name === name), 4200)
  check(!!found, name + ' ' + state, found ? undefined : await rows())
  return found
}
await download('slow.txt')
const first = await has('running', 'slow.txt')
if (!first) finish()
await click(ui, 'button[aria-label^="Загрузки"]')
const panel = await connect(await target('about:blank'))
await waitFor(() => panel.evaluate("!!document.querySelector('.download')"))
await click(panel, 'button[aria-label="Приостановить"]')
await has('paused', 'slow.txt')
await click(panel, 'button[aria-label="Продолжить"]')
await has('running', 'slow.txt')
await click(panel, 'button[aria-label="Отменить загрузку"]')
await has('cancelled', 'slow.txt')
await click(panel, 'header button')
const library = await connect(await target('encrypt://downloads'))
check(!!await waitFor(() => library.evaluate("!!document.querySelector('.download')")), 'список в библиотеке')
await click(library, 'button[aria-label="Скачать заново"]')
const retry = await has('running', 'slow.txt')
if (retry) await ui.send({type:'Download', action:'cancel', id:retry.id})
check(!!await waitFor(async () => (await rows()).filter(r => r.state === 'cancelled').length === 2, 2000), 'немедленная отмена повтора')
await ui.send({ type: 'ActivateTab', id: (await ui.tabs()).tabs.find(t => t.url === url).id })
const start = name => ui.send({ type: 'Navigate', url: url + name })
await start('safe.txt')
await has('done', 'safe.txt')
check(existsSync(join(dir, 'safe.txt')) && readFileSync(join(dir, 'safe.txt'), 'utf8') === 'encrypt-test', 'содержимое файла')
await start('safe.txt')
await has('done', 'safe (1).txt')
await start('test.command')
const risk = await has('dangerous', 'test.command')
check(!existsSync(join(dir, 'test.command')), 'файл ждёт подтверждения')
if (risk) await ui.send({type:'Download', action:'discard', id:risk.id})
await has('cancelled', 'test.command')
await start('keep.command')
const keep = await has('dangerous', 'keep.command')
if (keep) await ui.send({ type: 'Download', action: 'keep', id: keep.id })
await has('done', 'keep.command')
check(existsSync(join(dir, 'keep.command')), 'подтверждённый файл сохранён')
await ui.send({ type:'Download', action:'clear', id:'' })
check(!!await waitFor(async () => !(await rows()).length) && existsSync(join(dir, 'safe.txt')), 'очистка сохраняет файлы')
finish()
