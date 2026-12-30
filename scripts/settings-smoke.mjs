#!/usr/bin/env node
// Проверка настроек и темы (задание 1.5, docs/settings.md) через Chrome DevTools Protocol:
// значения применяются во всех окнах и сохраняются, плохие отклоняются.
//
// Запуск (профиль новый, сеть не нужна):
//   dist/Encrypt.app/Contents/MacOS/Encrypt --remote-debugging-port=9444 --use-mock-keychain \
//       --profile-dir=/tmp/encrypt-settings &
//   node scripts/settings-smoke.mjs 9444 /tmp/encrypt-settings

import { join } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { check, connect, finish, openUi, pages, sleep, uiTargets, waitFor } from './smoke-lib.mjs'

const db = new DatabaseSync(join(process.argv[3] ?? '', 'encrypt.db'), { readOnly: true })
const stored = () =>
  Object.fromEntries(db.prepare('SELECT key, value FROM settings').all().map((row) => [row.key, JSON.parse(row.value)]))
const find = (prefix) => waitFor(async () => (await pages()).find((t) => t.url.startsWith(prefix)))
const look = `({ mode: document.documentElement.dataset.mode, tint: document.documentElement.classList.contains('site-tint'),
  accent: getComputedStyle(document.documentElement).getPropertyValue('--accent'),
  bg: getComputedStyle(document.body).backgroundColor })`

const ui = await openUi((await uiTargets())[0])
let newtab = await connect(await find('encrypt://newtab'))
await waitFor(() => newtab.evaluate(`!!document.querySelector('.settings-btn')`))

// --- Прежний выбор новой вкладки -------------------------------------------------
check(stored().newTab === undefined, 'профиль новый')
await newtab.evaluate(`localStorage.setItem('encrypt.newtab.v1', JSON.stringify({ wallpaper: 'dusk', showSites: false,
  sites: [{ id: 'a', title: 'Свой сайт', url: 'https://a.example/', color: null }] })); location.reload()`)
const adopted = await waitFor(() => stored().newTab)
check(adopted?.wallpaper === 'dusk' && adopted?.showSites === false, 'ядро приняло прежние обои и показ сайтов', adopted)

// --- Экран -----------------------------------------------------------------------
await waitFor(() => newtab.evaluate(`!!document.querySelector('.settings-btn')`))
await newtab.evaluate(`document.querySelector('.settings-btn').click()`)
const settings = await connect(await find('encrypt://settings'))
const heading = () => settings.evaluate(`document.querySelector('h2')?.textContent`)
check(!!(await waitFor(async () => (await heading()) === 'Новая вкладка')), 'шестерёнка открывает раздел «Новая вкладка»')
check(!!(await waitFor(async () => (await ui.tabs()).tabs.at(-1).title === 'Настройки')), 'вкладка называется «Настройки»')
const send = (command) => settings.evaluate(`window.encryptSettings.send(${JSON.stringify(JSON.stringify(command))})`)
const patch = (values) => send({ type: 'Change', patch: values })
/** Нажимает в экране то, что нажал бы пользователь. */
const press = (selector, text) =>
  settings.evaluate(`(() => { const el = [...document.querySelectorAll(${JSON.stringify(selector)})]
    .find((el) => el.textContent.trim().startsWith(${JSON.stringify(text)})); (el?.querySelector('input') ?? el)?.click(); return !!el })()`)

await press('nav button', 'Поиск')
const toggle = 'input[aria-label="Подсказки поисковика"]'
await waitFor(() => settings.evaluate(`!!document.querySelector('${toggle}')`))
check(await settings.evaluate(`document.querySelector('${toggle}')?.checked === false`), 'подсказки поисковика выключены по умолчанию')
await settings.evaluate(`document.querySelector('${toggle}')?.click()`)
check(!!(await waitFor(() => stored().search?.networkSuggestions === true)), 'включение подсказок записано в профиль')

// --- Тема -------------------------------------------------------------------------
await ui.send({ type: 'NewWindow' })
const second = await openUi(await waitFor(async () => (await uiTargets()).find((t) => t.id !== ui.id)))
await second.send({ type: 'NewTab', url: 'about:blank' })
const blank = await connect(await find('about:blank'))
const everywhere = async (test) => {
  const views = [ui, second, newtab, settings]
  return waitFor(async () => (await Promise.all(views.map((view) => view.evaluate(look)))).every((v) => v && test(v)), 3000)
}
const prefers = (mode) => waitFor(() => blank.evaluate(`matchMedia('(prefers-color-scheme: ${mode})').matches`), 3000)
check(!!(await everywhere((v) => v.mode === 'dark')), 'по умолчанию везде тёмная тема')
check(!!(await prefers('dark')), 'сайт видит prefers-color-scheme: dark')
await press('nav button', 'Внешний вид')
await sleep(200)
check(await press('.seg label', 'Светлый'), 'в экране есть «Светлый»')
check(!!(await everywhere((v) => v.mode === 'light')), 'светлая тема во всех окнах, на новой вкладке и в настройках')
check(!!(await prefers('light')), 'сайт видит prefers-color-scheme: light')
await patch({ mode: 'system' })
const system = await blank.evaluate(`matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light'`)
check(!!(await everywhere((v) => v.mode === system)), '«Как в системе» — одинаково везде', system)
await patch({ mode: 'light' })
await press('.palettes label', 'Изумрудная')
const emerald = await waitFor(async () => (await settings.evaluate(look)).bg === 'rgb(241, 244, 242)' && settings.evaluate(look))
check(!!emerald && !!(await everywhere((v) => v.accent === emerald.accent)), 'палитра меняется везде', emerald?.accent)
await patch({ siteTint: false })
check(!!(await everywhere((v) => v.tint === false || v.tint === undefined)), 'окраска под сайт выключается')

// Примерка цвета видна, но не сохраняется.
const accent = (view) => view.evaluate(look).then((v) => v.accent)
await send({ type: 'PreviewAccent', color: '#ff0000' })
const previewed = await waitFor(async () => (await accent(ui)) !== emerald.accent && (await accent(second)) !== emerald.accent)
check(!!previewed && !stored().theme.customAccent, 'примерка цвета видна в окнах и не сохраняется')
await patch({ customAccent: '#22c55e' })
check(!!(await waitFor(() => stored().theme.customAccent === '#22c55e')), 'свой цвет сохраняется')

// Новое окно сразу открывается с темой.
await second.send({ type: 'NewWindow' })
const third = await waitFor(async () => (await uiTargets()).find((t) => t.id !== ui.id && t.id !== second.id))
check(/mode=light&palette=emerald&accent=%2322c55e&tint=0/.test(third?.url), 'тема — в адресе интерфейса нового окна', third?.url)
const thirdUi = await openUi(third)
await thirdUi.send({ type: 'CloseTab', id: (await thirdUi.dom())[0].id })

// --- Плохие значения ------------------------------------------------------------
const good = JSON.stringify(stored())
for (const bad of [{ palette: 'neon' }, { mode: 'night' }, { customAccent: 'red' }, { wallpaper: 'x.png' }, { wallpaper: 'custom' },
  { engine: 'altavista' }, { engine: 'own99' }, { tabLayout: 'vertical' }])
  await patch(bad)
await sleep(300)
check(JSON.stringify(stored()) === good, 'плохие значения не сохраняются')

// --- Поисковики ------------------------------------------------------------------
const values = () => settings.evaluate(`window.__values`)
await settings.evaluate(`(() => { const prev = window.__encryptSettings
  window.__encryptSettings = (e) => { prev(e); if (e.type === 'Values') window.__values = e.values; if (e.type === 'EngineSaved') window.__saved = e } })()`)
const save = async (request, id, name, template) => {
  await send({ type: 'SaveEngine', request, id, name, template })
  return waitFor(() => settings.evaluate(`window.__saved?.request === ${request} && window.__saved`))
}
check((await save(101, null, 'Плохой', 'http://evil.example/?q=%s'))?.error?.includes('https://'), 'ядро отклоняет плохой шаблон')
check((await save(102, null, 'Первый', 'https://one.example/?q=%s'))?.error === null, 'свой поисковик добавлен')
await save(103, null, 'Второй', 'https://two.example/?q=%s')
const own = (await waitFor(async () => (await values())?.customEngines.length === 2 && values()))?.customEngines ?? []
check(own.length === 2 && own[0].id !== own[1].id, 'своих поисковиков несколько', own.map((e) => e.name))
await patch({ engine: own[1]?.id })
const engineOf = () => newtab.evaluate(`new URLSearchParams(location.search).get('name') ?? new URLSearchParams(location.search).get('engine')`)
check(!!(await waitFor(async () => (await engineOf()) === 'Второй')), 'новая вкладка получила свой поисковик')
await save(104, own[1]?.id, 'Второй+', 'https://two.example/find?q=%s')
check(!!(await waitFor(async () => (await engineOf()) === 'Второй+')), 'изменение поисковика доходит до новой вкладки')
await send({ type: 'DeleteEngine', id: own[1]?.id })
check(!!(await waitFor(async () => (await engineOf()) === 'google')), 'удалён выбранный — выбран Google')

// --- Новая вкладка ---------------------------------------------------------------
await patch({ wallpaper: 'mist', showSites: true })
const page = `({ wall: document.querySelector('.wallpaper').className, sites: [...document.querySelectorAll('.tile .label')].map((l) => l.textContent) })`
const view = await waitFor(async () => { const v = await newtab.evaluate(page); return v.wall.includes('mist') && v })
check(!!view, 'обои меняются на открытой новой вкладке')
check(view?.sites[0] === 'Свой сайт', 'набор сайтов остался на странице', view?.sites)

// --- Сброс и выход ----------------------------------------------------------------
await send({ type: 'Reset' })
check(!!(await everywhere((v) => v.mode === 'dark' && v.accent.trim() === '#8b5cf6')), 'сброс возвращает тему везде')
const after = await waitFor(() => stored().theme.mode === 'dark' && stored())
check(after?.search && !after.search.networkSuggestions, 'сброс выключает подсказки поисковика')
check(after?.newTab.wallpaper === 'aurora' && after?.search.custom.length === 1, 'сброс: обои по умолчанию, свои поисковики остались')
await send({ type: 'PreviewAccent', color: '#ff0000' })
await waitFor(async () => (await accent(ui)) !== '#8b5cf6')
const tab = (await ui.tabs()).tabs.find((t) => t.title === 'Настройки')
await ui.send({ type: 'CloseTab', id: tab.id })
check(!!(await waitFor(async () => (await accent(ui)).trim() === '#8b5cf6')), 'закрыли настройки во время примерки — цвет вернулся')

finish()
