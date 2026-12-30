// Отдельный пустой профиль, --enable-automation --use-fake-device-for-media-stream.
import { join } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { createServer } from 'node:http'
import { check, connect, finish, openUi, pages, sleep, uiTargets, waitFor } from './smoke-lib.mjs'

const server = createServer((_, res) => {
  res.setHeader('Content-Type', 'text/html; charset=utf-8')
  res.end('<title>Проверка разрешений</title>')
}).listen(0, '127.0.0.1')
await new Promise(resolve => server.once('listening', resolve))
const root = 'http://127.0.0.1:' + server.address().port
const ui = await openUi((await uiTargets())[0])
const flags = (await ui.call('Browser.getBrowserCommandLine'))?.arguments ?? []
if (!flags.includes('--use-fake-device-for-media-stream') || flags.includes('--use-fake-ui-for-media-stream')) {
  throw Error('Нужен профиль с виртуальными устройствами и настоящими запросами')
}
const target = prefix => waitFor(async () => (await pages()).find(p => p.url.startsWith(prefix)))
await ui.send({ type: 'Navigate', url: root + '/' })
const page = await connect(await target(root))
await waitFor(() => page.evaluate("document.readyState === 'complete'"))
await page.call('Emulation.setFocusEmulationEnabled', { enabled: true })
const ask = expression => page.evaluate(`window.answer = ''; void (${expression})`)
const media = constraints => ask(`navigator.mediaDevices.getUserMedia(${constraints}).then(s => {window.stream=s; window.answer='ok'}, e=>window.answer=e.name)`)
const stop = () => page.evaluate('window.stream?.getTracks().forEach(t=>t.stop())')
const prompt = () => ui.evaluate("document.querySelector('[aria-label=\"Запрос разрешения\"]')?.innerText")
const click = label => ui.evaluate(`document.querySelector('[aria-label="${label}"]')?.click()`)
const answer = () => waitFor(() => page.evaluate('window.answer'), 2500)
const question = async text => {
  const shown = await waitFor(prompt, 2500)
  check(shown?.includes(root) && shown.includes(text), text, shown || await page.evaluate('window.answer'))
  return shown
}
await media('{video:true}')
if (await question('камеру')) {
  await click('Разрешить')
  check(!!await prompt(), 'случайный клик заблокирован')
  await sleep(670)
  check(await ui.evaluate(`!document.querySelector('[aria-label="Разрешить"]').dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',cancelable:true,bubbles:true}))`), 'Enter заблокирован')
  await click('Только сейчас')
  check(await answer() === 'ok', 'доступ к виртуальной камере', await page.evaluate('window.answer'))
  const mark = () => ui.evaluate("!!document.querySelector('[aria-label^=\"Камера работает\"]') && !!document.querySelector('.tab .capture')")
  check(!!await waitFor(mark, 1600), 'два индикатора камеры')
  await stop()
  check(!!await waitFor(async () => !(await mark()), 1600), 'индикатор погас')
  await media('{video:true}')
  check(await answer() === 'ok' && !await prompt(), 'повтор в этой вкладке')
  await stop()
}
await media('{audio:true}')
await question('микрофон')
await click('Не разрешать')
check(await answer() === 'NotAllowedError', 'отказ микрофону')
const simulated = await page.call('Emulation.setGeolocationOverride', { latitude: 0, longitude: 0, accuracy: 100 })
if (!simulated) throw Error('Не удалось задать тестовые координаты')

await ask("navigator.geolocation.getCurrentPosition(()=>window.answer='ok', e=>window.answer=e.code)")
await question('где вы')
await click('Не разрешать')
check(await answer() === 1, 'отказ геопозиции')

await ask('Notification.requestPermission().then(v=>window.answer=v)')
const notification = await question('уведомления')
check(notification && !notification.includes('Только сейчас'), 'уведомления без временного разрешения')
await click('Не разрешать')
check(await answer() === 'denied', 'отказ уведомлениям')
await ui.send({type:'ShowPermissions'})
const settings = await connect(await target('encrypt://settings'))
const rows = () => settings.evaluate(`[...document.querySelectorAll('li .values select')].map(s=>s.value)`)
await waitFor(async () => (await rows())?.length, 2000)
check((await rows())?.join() === 'deny,deny,deny','три сохранённых решения без камеры', await rows())
const db = new DatabaseSync(join(process.argv[3], 'encrypt.db'), { readOnly: true, timeout: 3000 })
const stored = () => JSON.parse(db.prepare("SELECT value FROM settings WHERE key='sitePermissions'").get()?.value ?? '{}')[root]
check(!!await waitFor(() => stored()?.notifications === 'deny', 1500) && !stored()?.camera, 'разовый доступ не попал в базу')
await settings.evaluate(`(() => {
  const select = document.querySelector('li .values select')
  select.value = 'allow'
  select.dispatchEvent(new Event('change', { bubbles: true }))
})()`)
check(!!await waitFor(() => stored()?.microphone === 'allow', 1500), 'изменение разрешения в настройках')
await settings.evaluate(`document.querySelector('[aria-label^="Забыть разрешения"]')?.click()`)
check(!!await waitFor(async () => (await rows())?.length===0, 1500), 'сброс сайта')
check(!!await waitFor(() => !stored(), 1500), 'удаление из базы профиля')
db.close()
const original = (await ui.tabs()).tabs.find(t => t.url === root + '/')
await ui.send({type:'ActivateTab', id:original.id, keepFocus:false})
await sleep(350)
const status = name => page.evaluate(`navigator.permissions.query({name:'${name}'}).then(s=>s.state)`)
for (const name of ['notifications','geolocation']) {
  check(await status(name) === 'prompt', 'сброс в Chromium ' + name, await status(name))
}
await ask("navigator.geolocation.getCurrentPosition(p=>window.answer=p.coords.latitude===0?'mock':'error',e=>window.answer=e.code)")
if (await question('где вы')) {
  await sleep(680)
  await click('Только сейчас')
  check(await answer()==='mock', 'временная геопозиция на эмуляторе', await page.evaluate('window.answer'))
  check(await status('geolocation')==='prompt','нет постоянного доступа в Chromium',await status('geolocation'))
}
await media('{video:true,audio:true}')
if(await question('камеру и микрофон')) {
  await ui.send({type:'NewTab',url:root+'/other'})
  check(await answer()==='NotAllowedError' && !await prompt(),'смена вкладки отменяет запрос')
}
finish()
