// Отдельный пустой профиль. Аргумент — порт CDP. Все страницы на 127.0.0.1.
import { createServer } from 'node:http'
import { check, connect, finish, openUi, pages, sleep, uiTargets, waitFor } from './smoke-lib.mjs'

let requests = 0
const server = createServer((req, res) => {
  requests++
  res.setHeader('Content-Type', 'text/html; charset=utf-8')
  const left = req.url === '/a'
  res.end(`<title>${left ? 'Сосна' : 'Клён'}</title><style>body{height:3000px;background:${left?'#f6eee4':'#e5f2f2'};padding:24px;font:20px system-ui}</style>
    <h1>${left ? 'Сосна' : 'Клён'}</h1><p>Цена: ${left ? 120 : 150} CHF</p><p>Вес: ${left ? 3 : 4} кг</p><input value="секрет">`)
}).listen(0, '127.0.0.1')
await new Promise(r => server.once('listening', r))
const root = 'http://127.0.0.1:' + server.address().port
const ui = await openUi((await uiTargets())[0])
const click = (page, selector) => page.evaluate(`document.querySelector('${selector}')?.click()`)
const button = label => click(ui, `[aria-label="${label}"]`)
const target = url => waitFor(async () => (await pages()).find(p => p.url === url))
const ready = url => waitFor(async () => (await ui.tabs()).tabs.find(t => t.url === url && !t.loading && t.title))
await ui.send({ type:'Navigate', url:root+'/b' })
const b = await ready(root+'/b')
await ui.send({ type:'NewTab', url:root+'/a' })
const a = await ready(root+'/a')
const left = await connect(await target(root+'/a'))
const right = await connect(await target(root+'/b'))
const size = page => page.evaluate('[innerWidth,innerHeight,document.visibilityState]')
const width = (await size(left))[0]
await left.evaluate("document.querySelector('input').value='черновик'; scrollTo(0,550)")
await button('Открыть рядом')
const pop = await connect(await target('about:blank'))
await waitFor(() => pop.evaluate("!!document.querySelector('.choices button')"))
await click(pop,'.choices button')
check(!!await waitFor(async () => (await ui.tabs()).pair?.join() === [a.id,b.id].join(), 2000),'открытие пары')
await sleep(500)
const l = await size(left), r = await size(right)
check(l[2] === 'visible' && r[2] === 'visible' && Math.abs(l[0]-r[0]) <= 1 && Math.abs(l[0]+r[0]+2-width)<3 && l[1]>200,'две равные видимые страницы',{width,l,r})
const fields = () => ui.evaluate("[...document.querySelectorAll('.address input')].map(i=>i.value)")
check((await fields()).join() === [root+'/a',root+'/b'].join(),'адреса в порядке страниц',await fields())
const shot = async (page, name) => {
  if (!process.env.DUET_SHOTS) return
  const { writeFileSync } = await import('node:fs')
  const img = await page.call('Page.captureScreenshot', { format: 'png' })
  if (img) writeFileSync(process.env.DUET_SHOTS + '/' + name + '.png', Buffer.from(img.data, 'base64'))
}
await shot(ui, 'toolbar')
const before = requests
await button('Сравнить страницы')
const result = await waitFor(() => pop.evaluate("document.querySelector('.entry') && document.body.innerText"),3000)
check(result?.includes('120 CHF') && result.includes('150 CHF') && result.includes('Вес') && !result.includes('секрет'),'локальное сравнение',result)
await sleep(180)
await shot(pop, 'compare')
check(before === requests,'без новых запросов к сайтам')
await click(pop,'button[aria-label="Закрыть"]')
await button('Поменять страницы местами')
check(!!await waitFor(async () => (await fields())[0]===root+'/b',1500),'перестановка')
check(await left.evaluate("scrollY===550 && document.querySelector('input').value==='черновик'"),'сохранены прокрутка и ввод')
await click(ui,'.address-wrap button[aria-label*="заклад"]')
check(!!await waitFor(async () => (await ui.tabs()).active===b.id && await pop.evaluate("!!document.querySelector('form')"),2000),'звезда у второй страницы')
await sleep(250)
await click(pop,'button[type=button]')
check(!!await waitFor(()=>ui.evaluate("!document.querySelector('.address button[aria-pressed=true]')"),1500),'удаление из второй панели')
await ui.send({type:'NewTab',url:root+'/third'})
await ready(root+'/third')
check((await fields()).length === 1 && (await size(left))[2] === 'hidden', 'переход на третью вкладку')
await ui.send({type:'ActivateTab',id:b.id})
check(!!await waitFor(async () => (await fields()).length === 2 && (await size(left))[2] === 'visible',2000),'пара восстановлена')
await ui.evaluate(`(() => {
  const input = document.querySelector('[aria-label="Адрес справа"]')
  input.focus()
  input.value='${root}/edited'
  input.dispatchEvent(new Event('input', { bubbles: true }))
  input.dispatchEvent(new KeyboardEvent('keydown', {key:'Enter', bubbles:true}))
})()`)
check(!!await waitFor(async () => (await fields()).join() === [root+'/b',root+'/edited'].join(),2000),'ввод справа меняет только правую страницу', await fields())
check((await ui.tabs()).tabs.find(t => t.id===a.id)?.url === root+'/edited' && (await ui.tabs()).tabs.find(t => t.id===b.id)?.url === root+'/b','обе вкладки сохранили свои адреса')
await ui.send({type:'ActivateTab',id:b.id})
await button('Разъединить вкладки')
check(!!await waitFor(async () => (await size(left))[2] === 'hidden' && (await size(right))[0]===width,2000),'возврат к одной странице')
// Повторно используем те же BrowserView без смены активной вкладки.
for (let attempt = 1; attempt <= 4; attempt++) {
  await ui.send({ type: 'PairTabs', id: a.id })
  const split = await waitFor(async () => {
    const [one, two] = await Promise.all([size(left), size(right)])
    return one[2] === 'visible' && two[2] === 'visible' &&
      Math.abs(one[0] - two[0]) <= 1 && Math.abs(one[0] + two[0] + 2 - width) <= 1
  }, 1500)
  check(!!split, 'равные половины при повторном открытии ' + attempt, [(await size(right))[0], (await size(left))[0]])
  await ui.send({ type: 'UnpairTabs' })
  check(!!await waitFor(async () => (await size(right))[0] === width && (await size(left))[2] === 'hidden', 1500),
    'полная ширина после закрытия ' + attempt)
}
await ui.send({ type:'PairTabs' })
check(!!await waitFor(async () => (await ui.tabs()).pair?.length===2,2000),'новая вкладка справа')
check(!!await waitFor(()=>ui.evaluate(`document.activeElement.getAttribute('aria-label') === 'Адрес справа'`),1500),'фокус в новом правом поле')
const blank = (await ui.tabs()).active
await ui.send({type:'CloseTab', id:blank})
check(!!await waitFor(async () => !(await ui.tabs()).pair && (await fields()).length===1,2000),'закрытие половины')
check((await ui.tabs()).active === b.id,'при закрытии остаётся вторая половина')
finish()
