#!/usr/bin/env node
// Проверка повторного запуска с тем же профилем (задание 1.5, docs/windows.md): вместо окна
// Chrome — последнее окно Encrypt. Скрипт сам запускает вторую копию, сеть не нужна.
//
// Запуск:
//   APP=dist/Encrypt.app/Contents/MacOS/Encrypt
//   $APP --remote-debugging-port=9222 --use-mock-keychain --profile-dir=/tmp/encrypt-relaunch &
//   node scripts/relaunch-smoke.mjs 9222 $APP /tmp/encrypt-relaunch

import { spawn } from 'node:child_process'
import { createServer } from 'node:http'
import { check, finish, openUi, sleep, uiTargets, waitFor } from './smoke-lib.mjs'

const [app, profile] = process.argv.slice(3)
const port = process.argv[2]
if (!app || !profile) {
  console.log('Нужны путь к Encrypt и папка профиля')
  process.exit(2)
}
/** Все цели CDP, не только страницы: окно Chrome приносит с собой и служебные. */
const chromeTargets = async () =>
  (await (await fetch(`http://127.0.0.1:${port}/json/list`)).json())
    .map((t) => t.url)
    .filter((url) => /^chrome(-untrusted)?:\/\//.test(url))

const server = createServer((_, response) => response.end('<!doctype html><title>outside</title>')).listen(0, '127.0.0.1')
await new Promise((r) => server.once('listening', r))
const page = `http://127.0.0.1:${server.address().port}/outside`

function relaunch(...args) {
  return new Promise((resolve) => {
    const copy = spawn(app, ['--use-mock-keychain', `--profile-dir=${profile}`, ...args], { stdio: 'ignore' })
    const timer = setTimeout(() => (copy.kill(), resolve('не завершилась')), 10000)
    copy.on('exit', (code) => (clearTimeout(timer), resolve(code)))
  })
}

const ui = await openUi((await uiTargets())[0])
const before = (await ui.dom()).length

check((await relaunch()) === 0, 'вторая копия завершается без ошибки')
await sleep(1000)
check((await uiTargets()).length === 1 && (await ui.dom()).length === before, 'без адреса новых окон и вкладок нет')

await relaunch(`--url=${page}`)
const opened = await waitFor(async () => (await ui.tabs()).tabs.find((t) => t.url === page && t.title === 'outside'))
check(opened && (await ui.tabs()).active === opened.id, 'адрес открывается активной вкладкой')

const count = (await ui.dom()).length
for (const url of ['file:///etc/hosts', 'chrome://settings/', 'encrypt://ui/index.html', 'encrypt://newtab/', 'javascript:alert(1)', 'просто текст'])
  await relaunch(`--url=${url}`)
await sleep(1000)
check((await ui.dom()).length === count, 'служебные адреса и текст не открываются', (await ui.tabs()).tabs.map((t) => t.url))
check((await uiTargets()).length === 1, 'окно Encrypt по-прежнему одно')
check((await chromeTargets()).length === 0, 'окно с интерфейсом Chrome не появилось', await chromeTargets())

server.close()
server.closeAllConnections()
finish()
