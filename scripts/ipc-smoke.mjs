#!/usr/bin/env node
// Проверка IPC, вкладок и изоляции служебной вьюшки, страниц новой вкладки, настроек и истории
// (задания 0.3, 1.1, 1.2, 1.5 и 2.2, docs/ipc.md, docs/tabs.md) через Chrome DevTools Protocol.
// Без зависимостей: Node ≥ 22 (встроенный WebSocket).
//
// Запуск (стартовая страница должна быть example.com):
//   dist/Encrypt.app/Contents/MacOS/Encrypt --remote-debugging-port=9444 --use-mock-keychain \
//       --profile-dir=/tmp/encrypt-smoke --url=https://example.com &
//   node scripts/ipc-smoke.mjs 9444
//
// Сеть нужна: страницы example.com / example.org.

const port = Number(process.argv[2] ?? 9444)
const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
let failures = 0
const check = (ok, name, detail = '') => {
  console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}${detail ? `  (${detail})` : ''}`)
  if (!ok) failures++
}

async function targets() {
  const res = await fetch(`http://127.0.0.1:${port}/json/list`)
  return (await res.json()).filter((t) => t.type === 'page')
}

class Session {
  static async open(target) {
    const s = new Session()
    s.ws = new WebSocket(target.webSocketDebuggerUrl)
    s.id = 0
    s.pending = new Map()
    s.ws.onmessage = (m) => {
      const msg = JSON.parse(m.data)
      if (msg.id && s.pending.has(msg.id)) {
        s.pending.get(msg.id)(msg)
        s.pending.delete(msg.id)
      }
    }
    await new Promise((r, j) => ((s.ws.onopen = r), (s.ws.onerror = j)))
    return s
  }
  call(method, params = {}) {
    const id = ++this.id
    this.ws.send(JSON.stringify({ id, method, params }))
    return new Promise((r) => this.pending.set(id, r))
  }
  // Выполняет выражение в проверяемой странице через CDP Runtime.evaluate.
  async evaluate(expression) {
    const res = await this.call('Runtime.evaluate', {
      expression,
      awaitPromise: true,
      returnByValue: true,
      // Как действие пользователя: иначе Chromium блокирует всплывающие окна.
      userGesture: true,
    })
    if (res.result?.exceptionDetails) {
      return { error: res.result.exceptionDetails.exception?.description ?? 'exception' }
    }
    return res.result?.result?.value
  }
  close() {
    this.ws.close()
  }
}

async function waitFor(fn, timeout = 8000) {
  const end = Date.now() + timeout
  while (Date.now() < end) {
    const v = await fn()
    if (v) return v
    await sleep(100)
  }
  return null
}

const findPage = async (pred) => (await targets()).find(pred)
const siteTarget = () =>
  findPage((t) => !t.url.startsWith('encrypt://') && !t.url.startsWith('devtools://'))

const uiT = await waitFor(() => findPage((t) => t.url.startsWith('encrypt://ui/')))
const siteT = await waitFor(() => siteTarget())
check(!!uiT, 'служебная вьюшка загружена', uiT?.url)
check(!!siteT, 'вьюшка сайта загружена', siteT?.url)
if (!uiT || !siteT) process.exit(1)

const ui = await Session.open(uiT)
const site = await Session.open(siteT)
const siteUrl = () => site.evaluate('location.href')
const uiState = () =>
  ui.evaluate(`({
    address: document.querySelector('.address input')?.value,
    back: !document.querySelector('[aria-label="Назад"]')?.disabled,
    forward: !document.querySelector('[aria-label="Вперёд"]')?.disabled,
  })`)

// --- Мост есть только у интерфейса ----------------------------------------
check(
  (await ui.evaluate('typeof window.encryptIpc?.send')) === 'function',
  'интерфейс получил window.encryptIpc.send',
)
check(
  (await ui.evaluate(`(() => { const b = window.encryptIpc; window.encryptIpc = null;
     return window.encryptIpc === b })()`)) === true,
  'мост нельзя подменить (read-only)',
)
check(
  (await site.evaluate('typeof window.encryptIpc')) === 'undefined',
  'страница сайта НЕ получила window.encryptIpc',
)

// --- Команды ---------------------------------------------------------------
// Дожидаемся, пока страница откроется: адрес во вкладке виден ещё до ответа сайта, а
// переход с неоткрывшейся страницы не попал бы в историю, и «Назад» осталась бы неактивной.
await waitFor(
  () => site.evaluate(`location.href.startsWith('https://example.com') && document.readyState === 'complete'`),
  15000,
)
await waitFor(async () => (await uiState())?.address?.startsWith('https://example.com'))
check(
  (await uiState())?.address?.startsWith('https://example.com'),
  'адресная строка показывает адрес сайта',
  (await uiState())?.address,
)
check((await uiState())?.back === false, 'кнопка «Назад» неактивна на первой странице')

await ui.evaluate(`(() => {
  const input = document.querySelector('.address input')
  input.focus()
  input.value = 'example.org'
  input.dispatchEvent(new Event('input', { bubbles: true }))
  input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }))
})()`)
const navigated = await waitFor(async () => (await siteUrl())?.startsWith('https://example.org'))
check(!!navigated, 'Enter в адресной строке → Navigate (example.org)', await siteUrl())
const backOn = await waitFor(async () => (await uiState())?.back)
check(!!backOn, '«Назад» стала активной после перехода')

// Отклик: клик по «Назад» → первое событие ядра.
const latency = await ui.evaluate(`new Promise((resolve) => {
  const prev = window.__encryptReceive
  let t0 = 0
  window.__encryptReceive = (e) => { prev(e); if (t0) { const dt = performance.now() - t0; t0 = 0;
    window.__encryptReceive = prev; resolve({ event: dt }) } }
  t0 = performance.now()
  document.querySelector('[aria-label="Назад"]').click()
  setTimeout(() => resolve(null), 3000)
})`)
check(
  latency && latency.event < 16,
  'отклик: клик «Назад» → событие ядра < 16 мс',
  latency ? `${latency.event.toFixed(1)} мс` : 'нет события',
)
const wentBack = await waitFor(async () => (await siteUrl())?.startsWith('https://example.com'))
check(!!wentBack, '«Назад» вернула на example.com', await siteUrl())
const fwdOn = await waitFor(async () => (await uiState())?.forward)
check(!!fwdOn, '«Вперёд» стала активной')

await ui.evaluate(`document.querySelector('[aria-label="Вперёд"]').click()`)
check(
  !!(await waitFor(async () => (await siteUrl())?.startsWith('https://example.org'))),
  '«Вперёд» перешла на example.org',
)
await ui.evaluate(`document.querySelector('[aria-label="Обновить"]').click()`)
await sleep(1500)
check((await siteUrl())?.startsWith('https://example.org'), '«Обновить» работает')

// Опасные адреса из адресной строки отклоняются ядром.
for (const bad of ['javascript:alert(1)', 'file:///etc/passwd', 'encrypt://ui/index.html']) {
  await ui.evaluate(`window.encryptIpc.send(JSON.stringify({ type: 'Navigate', url: ${JSON.stringify(bad)} }))`)
  await sleep(700)
  check((await siteUrl())?.startsWith('https://example.org'), `ядро отклонило адрес ${bad}`)
}
// Мусор и чужие типы не ломают ядро.
await ui.evaluate(`window.encryptIpc.send('{"type":"Exit"}'); window.encryptIpc.send('not json')`)
await sleep(300)
check((await siteUrl())?.startsWith('https://example.org'), 'неизвестные команды игнорируются')

// --- Атаки со стороны сайта -----------------------------------------------
// 1. Встроить интерфейс во фрейм (DISPLAY_ISOLATED).
const framed = await site.evaluate(`new Promise((resolve) => {
  const f = document.createElement('iframe')
  f.src = 'encrypt://ui/index.html'
  document.body.append(f)
  setTimeout(() => { let bridge = 'нет доступа'; try { bridge = typeof f.contentWindow.encryptIpc } catch {}
    resolve(bridge) }, 1500)
})`)
check(framed !== 'object', 'сайт не может встроить encrypt://ui во фрейм и получить мост', String(framed))

// 2. Перейти на интерфейс сам (renderer-initiated).
await site.evaluate(`location.href = 'encrypt://ui/index.html'`)
await sleep(1500)
let s2 = await siteTarget()
check(!!s2 && !s2.url.startsWith('encrypt://'), 'сайт не может перейти на encrypt://ui', s2?.url)

// 3. Открыть интерфейс в новом окне.
await site.evaluate(`void window.open('encrypt://ui/index.html')`)
await sleep(1500)
const uiPages = (await targets()).filter((t) => t.url.startsWith('encrypt://ui/'))
check(uiPages.length === 1, 'window.open(encrypt://ui) не создаёт вторую копию интерфейса', `${uiPages.length}`)

// 4. Переход, начатый браузером (как ввод в адресной строке): блокирует on_before_browse.
const s3 = await siteTarget()
const site2 = await Session.open(s3)
await site2.call('Page.navigate', { url: 'encrypt://ui/index.html' })
await sleep(1500)
const s4 = await siteTarget()
check(!!s4 && !s4.url.startsWith('encrypt://'), 'вьюшка сайта не открывает encrypt://ui даже по команде браузера', s4?.url)
check((await site2.evaluate('typeof window.encryptIpc')) === 'undefined', 'у сайта по-прежнему нет моста')
site2.close()

// --- Вкладки -----------------------------------------------------------------
const uiTabs = () =>
  ui.evaluate(`[...document.querySelectorAll('.tab:not([aria-hidden])')].map((t) => ({
    label: t.querySelector('.title')?.textContent ?? t.ariaLabel, pinned: t.classList.contains('pinned'),
    active: t.getAttribute('aria-selected') === 'true', name: t.ariaLabel }))`)
const newTabPages = async () => (await targets()).filter((t) => t.url.startsWith('encrypt://newtab'))

check((await uiTabs())?.length === 1, 'в начале одна вкладка', JSON.stringify(await uiTabs()))

// Новая вкладка: страница encrypt://newtab, пустая адресная строка с фокусом.
await ui.evaluate(`window.encryptIpc.send(JSON.stringify({ type: 'NewTab' }))`)
const ntT = await waitFor(async () => (await newTabPages())[0])
check(!!ntT, 'NewTab открывает encrypt://newtab/', ntT?.url)
const twoTabs = await waitFor(async () => (await uiTabs())?.length === 2 && (await uiTabs())[1].active)
check(!!twoTabs, 'полоса вкладок: две вкладки, активна новая', JSON.stringify(await uiTabs()))
check((await uiState())?.address === '', 'на новой вкладке адресная строка пустая', (await uiState())?.address)
check(
  (await ui.evaluate(`document.activeElement?.ariaLabel === 'Адресная строка'`)) === true,
  'фокус в адресной строке',
)
if (ntT) {
  const nt = await Session.open(ntT)
  check((await nt.evaluate('typeof window.encryptIpc')) === 'undefined', 'у страницы новой вкладки НЕТ моста')
  console.log(`INFO  navigator.languages на новой вкладке: ${await nt.evaluate('navigator.languages.join()')}`)
  // Страница новой вкладки не уходит на локальные и служебные адреса.
  for (const bad of ['file:///etc/passwd', 'encrypt://ui/index.html', 'chrome://settings', 'encrypt://other/']) {
    await nt.evaluate(`location.href = ${JSON.stringify(bad)}`)
    await sleep(800)
    const now = (await newTabPages())[0]
    check(!!now, `новая вкладка не открывает ${bad}`, now?.url)
  }
  nt.close()
}

// Переключение и закрытие командами интерфейса.
const ids = await ui.evaluate(`new Promise((resolve) => {
  const prev = window.__encryptReceive
  window.__encryptReceive = (e) => { prev(e); if (e.type === 'TabsChanged') { window.__encryptReceive = prev;
    resolve(e.tabs.map((t) => t.id)) } }
  window.encryptIpc.send(JSON.stringify({ type: 'MoveTab', id: 0, index: 0 }))
  window.encryptIpc.send(JSON.stringify({ type: 'ActivateTab', id: 0 }))
  setTimeout(() => resolve(null), 2000)
})`)
// Несуществующая вкладка (id 0) ничего не меняет; список берём из полосы через событие.
const list = await ui.evaluate(`new Promise((resolve) => {
  const prev = window.__encryptReceive
  window.__encryptReceive = (e) => { prev(e); if (e.type === 'TabsChanged') { window.__encryptReceive = prev;
    resolve(e) } }
  document.querySelector('.tab').click()
  setTimeout(() => resolve(null), 2000)
})`)
check(ids === null, 'команды с несуществующей вкладкой игнорируются')
check(!!list && list.active === list.tabs[0].id, 'клик по вкладке активирует её', JSON.stringify(list?.active))
check((await uiState())?.address?.startsWith('https://example.org'), 'адресная строка снова показывает сайт')

const [firstId, newId] = list ? list.tabs.map((t) => t.id) : []
await ui.evaluate(`window.encryptIpc.send(JSON.stringify({ type: 'MoveTab', id: ${newId}, index: 0 }))`)
const moved = await waitFor(async () => (await uiTabs())?.[0]?.label === 'Новая вкладка')
check(!!moved, 'MoveTab переставляет вкладки', JSON.stringify(await uiTabs()))

// Звук: команда ядра меняет состояние вкладки.
const mute = (muted) =>
  ui.evaluate(`window.encryptIpc.send(JSON.stringify({ type: 'SetTabMuted', id: ${newId}, muted: ${muted} }))`)
await mute(true)
check(!!(await waitFor(async () => (await uiTabs())?.[0]?.name.includes('звук выключен'))), 'SetTabMuted выключает звук вкладки')
await mute(false)
check(!!(await waitFor(async () => !(await uiTabs())?.[0]?.name.includes('звук'))), 'SetTabMuted включает звук обратно')

// Чего в браузере ещё нет, того нет и в полосе.
const extraButtons = await ui.evaluate(`[...document.querySelectorAll('button')].map((b) => b.ariaLabel)
  .filter((l) => !/^(Назад|Вперёд|Обновить|Остановить загрузку|Новая вкладка|Закрыть вкладку.*)$/.test(l))`)
check(extraButtons?.length === 0, 'в интерфейсе нет неработающих кнопок', extraButtons?.join())

// 20 вкладок: полоса успевает за кадром (16 мс) при переключении и переносе.
await ui.evaluate(`for (let i = 0; i < 18; i++) window.encryptIpc.send(JSON.stringify({ type: 'NewTab' }))`)
check(!!(await waitFor(async () => (await uiTabs())?.length === 20)), 'открыто 20 вкладок', `${(await uiTabs())?.length}`)
await sleep(1500)
const many = await ui.evaluate(`(async () => {
  const times = []
  const id = (t) => Number(t.dataset.sortId)
  for (let i = 0; i < 20; i++) {
    const tabs = [...document.querySelectorAll('.tab:not([aria-hidden])')]
    const prev = window.__encryptReceive
    times.push(await new Promise((resolve) => {
      const t0 = performance.now()
      window.__encryptReceive = (e) => { prev(e)
        if (e.type !== 'TabsChanged') return
        window.__encryptReceive = prev
        // Обновление DOM Svelte — в микрозадаче; дальше считаем раскладку.
        queueMicrotask(() => queueMicrotask(() => { document.querySelector('.list').offsetWidth
          resolve(performance.now() - t0) })) }
      window.encryptIpc.send(JSON.stringify(i % 2 ? { type: 'MoveTab', id: id(tabs[i % 18 + 1]), index: 3 }
        : { type: 'ActivateTab', id: id(tabs[(i * 7) % 20]) }))
    }))
    await new Promise((r) => setTimeout(r, 60))
  }
  return times.sort((a, b) => a - b)
})()`)
check(many?.[10] < 16, '20 вкладок: медиана отклика < 16 мс', many && `медиана ${many[10].toFixed(1)}, худший ${many[19].toFixed(1)} мс`)
await ui.evaluate(`[...document.querySelectorAll('.tab:not([aria-hidden])')].map((t) => Number(t.dataset.sortId))
  .filter((id) => id !== ${firstId} && id !== ${newId})
  .forEach((id) => window.encryptIpc.send(JSON.stringify({ type: 'CloseTab', id })))`)
check(!!(await waitFor(async () => (await uiTabs())?.length === 2)), 'лишние вкладки закрыты')

await ui.evaluate(`window.encryptIpc.send(JSON.stringify({ type: 'CloseTab', id: ${newId} }))`)
const closed = await waitFor(async () => (await uiTabs())?.length === 1 && !(await newTabPages()).length)
check(!!closed, 'CloseTab закрывает вкладку и её браузер', JSON.stringify(await uiTabs()))

// Ссылка target=_blank открывает вкладку рядом; сайт не открывает encrypt://newtab.
const site3 = await Session.open(await siteTarget())
await site3.evaluate(`(() => { const a = document.createElement('a'); a.href = 'https://example.net/';
  a.target = '_blank'; document.body.append(a); a.click() })()`)
const linkTab = await waitFor(async () => (await uiTabs())?.length === 2)
check(!!linkTab, 'ссылка target=_blank открывает новую вкладку', JSON.stringify(await uiTabs()))
await site3.evaluate(`void window.open('encrypt://newtab/')`)
await site3.evaluate(`location.href = 'encrypt://newtab/'`)
await sleep(1500)
check(!(await newTabPages()).length, 'сайт не может открыть encrypt://newtab (переход и window.open)')
site3.close()
const all = await ui.evaluate(`new Promise((resolve) => {
  const prev = window.__encryptReceive
  window.__encryptReceive = (e) => { prev(e); if (e.type === 'TabsChanged') { window.__encryptReceive = prev; resolve(e) } }
  window.encryptIpc.send(JSON.stringify({ type: 'ActivateTab', id: ${firstId} }))
  setTimeout(() => resolve(null), 2000)
})`)
const extra = all?.tabs.find((t) => t.id !== firstId)
if (extra) await ui.evaluate(`window.encryptIpc.send(JSON.stringify({ type: 'CloseTab', id: ${extra.id} }))`)
check(!!(await waitFor(async () => (await uiTabs())?.length === 1)), 'лишняя вкладка закрыта')

// --- Страницы браузера со своим мостом: настройки и история --------------------
const command = (c) => ui.evaluate(`window.encryptIpc.send(${JSON.stringify(JSON.stringify(c))})`)
for (const { host, bridge, ready, foreign } of [
  { host: 'settings', bridge: 'encryptSettings', ready: 'h1', foreign: { type: 'RemoveRange', range: { from: null, to: null } } },
  { host: 'history', bridge: 'encryptHistory', ready: 'h2', foreign: { type: 'Change', patch: { mode: 'light' } } },
]) {
  const origin = `encrypt://${host}`
  const own = async () => (await targets()).filter((t) => t.url.startsWith(origin))
  // Сайт не открывает страницу ни одним способом и моста не получает.
  const outside = await Session.open(await siteTarget())
  // Вкладка с прошлого шага могла ещё загружаться: смена страницы оборвала бы проверку.
  await waitFor(() => outside.evaluate(`document.readyState === 'complete' && location.protocol === 'https:'`))
  check((await outside.evaluate(`typeof window.${bridge}`)) === 'undefined', `${host}: у сайта моста НЕТ`)
  const framed = (session) => session.evaluate(`new Promise((resolve) => {
    const f = document.createElement('iframe')
    f.src = '${origin}/'
    document.body.append(f)
    setTimeout(() => { let found = 'нет доступа'
      try { found = typeof f.contentWindow.${bridge} + (f.contentDocument?.querySelector('${ready}') ? ' и страница' : '') } catch {}
      f.remove(); resolve(found) }, 1000)
  })`)
  const inSite = await framed(outside)
  check(['undefined', 'нет доступа'].includes(inSite), `${host}: сайт не встроит страницу во фрейм`, String(inSite))
  const fetched = await outside.evaluate(`fetch('${origin}/').then((r) => r.text(), () => 'отказ')`)
  check(fetched === 'отказ', `${host}: сайт не прочитает страницу через fetch`, String(fetched).slice(0, 40))
  await outside.evaluate(`void window.open('${origin}/')`)
  await outside.evaluate(`(() => { const a = document.createElement('a'); a.href = '${origin}/?section=newtab'
    document.body.append(a); a.click(); a.target = '_blank'; a.click(); a.remove() })()`)
  await outside.evaluate(`location.href = '${origin}/?section=newtab'`)
  await outside.call('Page.navigate', { url: `${origin}/` })
  await sleep(1500)
  check(!(await own()).length, `${host}: сайт не открывает страницу (переход, ссылка, окно, команда браузера)`)
  outside.close()

  // Адрес из адресной строки открывает страницу вкладкой, второй раз — ту же вкладку.
  await command({ type: 'Navigate', url: origin })
  const target = await waitFor(async () => (await own())[0])
  check(!!target, `${host}: открывается вкладкой`)
  await command({ type: 'Navigate', url: origin })
  await sleep(500)
  check((await own()).length === 1, `${host}: вторая вкладка не появляется`)
  if (!target) continue
  const page = await Session.open(target)
  await waitFor(() => page.evaluate(`!!document.querySelector('${ready}')`))
  check((await page.evaluate(`typeof window.${bridge}?.send`)) === 'function', `${host}: свой мост есть`)
  const others = ['encryptIpc', 'encryptSettings', 'encryptHistory'].filter((name) => name !== bridge)
  check(
    (await page.evaluate(`${JSON.stringify(others)}.every((name) => window[name] === undefined)`)) === true,
    `${host}: чужих мостов НЕТ`,
  )
  check(
    (await page.evaluate(`(() => { const b = window.${bridge}; window.${bridge} = null; return window.${bridge} === b })()`)) === true,
    `${host}: мост нельзя подменить`,
  )
  // Через этот мост ни вкладками, ни соседней страницей не управлять.
  const before = (await uiTabs())?.length
  for (const c of [{ type: 'NewTab' }, { type: 'Navigate', url: 'https://example.com/' }, { type: 'CloseTab', id: firstId }, foreign])
    await page.evaluate(`window.${bridge}.send(${JSON.stringify(JSON.stringify(c))})`)
  await page.evaluate(`window.${bridge}.send('not json')`)
  await sleep(700)
  check((await uiTabs())?.length === before, `${host}: мост не принимает команды вкладок`, `${(await uiTabs())?.length}`)

  // Сама вкладка никуда не уходит.
  for (const bad of ['https://example.com/', 'data:text/html,x', 'encrypt://ui/index.html', 'encrypt://newtab/',
    `encrypt://${host === 'history' ? 'settings' : 'history'}/`]) {
    await page.evaluate(`location.href = ${JSON.stringify(bad)}`)
    await sleep(400)
    await page.call('Page.navigate', { url: bad })
    await sleep(400)
    const now = (await own())[0]
    check(now?.id === target.id, `${host}: вкладка не уходит на ${bad}`, now?.url)
  }
  // Про about:blank CEF не спрашивает (это не загрузка), но моста у пустой страницы нет.
  await page.call('Page.navigate', { url: 'about:blank' })
  await sleep(500)
  check((await page.evaluate(`typeof window.${bridge}`)) === 'undefined', `${host}: на about:blank в этой вкладке моста нет`)
  await page.evaluate(`location.href = 'https://example.com/'`)
  await sleep(700)
  check((await page.evaluate('location.href')) === 'about:blank', `${host}: и оттуда на сайт не уйти`)
  await page.call('Page.navigate', { url: `${origin}/` })
  await waitFor(() => page.evaluate(`!!document.querySelector('${ready}')`))
  const inner = await framed(page)
  check(!inner.startsWith('object'), `${host}: во фрейме моста нет`, String(inner))

  // Адрес, введённый на этой вкладке, открывается в другом браузере, а она закрывается.
  page.close()
  await command({ type: 'Navigate', url: `example.net/?${host}` })
  const opened = await waitFor(() => findPage((t) => t.url === `https://example.net/?${host}`), 15000)
  check(!!opened && opened.id !== target.id, `${host}: сайт открывается в новой вкладке`, opened?.url)
  check(!!(await waitFor(async () => !(await own()).length)), `${host}: вкладка страницы закрылась`)
  if (opened) {
    const site = await Session.open(opened)
    check(
      (await site.evaluate('[window.encryptSettings, window.encryptHistory, window.encryptIpc].every((b) => b === undefined)')) === true,
      `${host}: у этого сайта мостов нет`,
    )
    site.close()
  }
}
// Адреса будущих разделов отложены: пустая страница по ним не открывается.
const beforeReserved = (await uiTabs())?.length
for (const url of ['encrypt://bookmarks', 'encrypt://downloads']) await command({ type: 'Navigate', url })
await sleep(500)
check(
  !(await findPage((t) => /^encrypt:\/\/(bookmarks|downloads)/.test(t.url))) && (await uiTabs())?.length === beforeReserved,
  'закладки и загрузки пока не открываются',
)

// 5. Служебная вьюшка не уходит с интерфейса.
await ui.evaluate(`location.href = 'https://example.com/'`)
await sleep(1500)
const uiNow = await findPage((t) => t.url.startsWith('encrypt://ui/'))
check(!!uiNow, 'служебная вьюшка не переходит на сайты', uiNow?.url)

ui.close()
site.close()
console.log(failures ? `\n${failures} FAIL` : '\nВсё прошло')
process.exit(failures ? 1 : 0)
