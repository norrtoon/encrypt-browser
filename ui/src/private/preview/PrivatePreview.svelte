<script lang="ts">
  /*
   * Превью 2.D2, только для разработки: npm run dev → /#private. Параметры:
   *   #private?private=0|1&view=page|newtab|close|ai|star|suggest&mode=light&palette=rose&window=400
   *   &find=empty|searching|some|none|many&place=bar|float&q=текст&ask=1&capture=1&files=3&local=1
   */
  import BrowserChrome from '../../chrome/BrowserChrome.svelte'
  import { FakeEngine, scenario } from '../../chrome/preview/fakeEngine.svelte'
  import { blankTab, TabsModel } from '../../chrome/preview/model.svelte'
  import DownloadsButton from '../../downloads/DownloadsButton.svelte'
  import FindBar from '../../find/FindBar.svelte'
  import type { FindResult } from '../../find/find'
  import BookmarkPopover from '../../library/BookmarkPopover.svelte'
  import { makeDownloads } from '../../library/preview/fakeLibrary.svelte'
  import PrivateNewTab from '../../newtab/PrivateNewTab.svelte'
  import CaptureMark from '../../permissions/CaptureMark.svelte'
  import PermissionPrompt from '../../permissions/PermissionPrompt.svelte'
  import Dialog from '../../settings/Dialog.svelte'
  import '../../settings/settings.css'
  import type { Suggestion } from '../../suggest/suggest'
  import SuggestionList from '../../suggest/SuggestionList.svelte'
  import { PALETTES } from '../../theme/palette'
  import { setTheme } from '../../theme/theme'
  import AiConsent from '../AiConsent.svelte'
  import { closeQuestion } from '../close'

  const params = new URLSearchParams(location.hash.split('?')[1] ?? '')
  const startPrivate = params.get('private') !== '0'
  const startView = params.get('view') ?? 'page'
  const startFind = params.get('find') ?? ''

  let isPrivate = $state(startPrivate)
  let mode = $state<'dark' | 'light'>(params.get('mode') === 'light' ? 'light' : 'dark')
  let palette = $state(PALETTES.find((p) => p.id === params.get('palette'))?.id ?? 'violet')
  let width = $state(Number(params.get('window')) || 0)
  let view = $state(startView)
  let find = $state(startFind)
  let place = $state(params.get('place') ?? 'bar')
  $effect.pre(() => void setTheme({ mode, palette, customAccent: null, privateWindow: isPrivate }))

  const s = scenario('default')
  const site = s.tabs[s.activeIndex]
  // В приватном окне нет закреплённых вкладок и вкладок агента.
  const own = startPrivate ? s.tabs.filter((t) => t === site || (!t.pinned && !t.aiControlled)).slice(0, 4) : s.tabs
  const start = startView === 'newtab' ? blankTab() : site
  const engine = new FakeEngine(new TabsModel(startView === 'newtab' ? [...own, start] : own, [], start.id))
  const model = engine.model
  const capture = params.get('capture') === '1'
  if (capture) model.update(start.id, { capturing: true })

  const RESULTS: Record<string, FindResult | null> = {
    some: { current: 3, total: 17, final: true },
    none: { current: 0, total: 0, final: true },
    many: { current: 3, total: 12_480, final: false },
  }
  let query = $state(params.get('q') ?? (startFind === 'empty' ? '' : 'север'))
  let result = $state(RESULTS[startFind] ?? null)
  let last = $state('')
  let asking = $state(params.get('ask') === '1')

  function step(direction: 1 | -1) {
    if (result) result = { ...result, current: ((result.current - 1 + direction + result.total) % result.total) + 1 }
  }

  const downloads = makeDownloads(8)
  const question = closeQuestion(downloads.slice(0, Number(params.get('files') ?? 1)))
  // Истории в списке нет: только запрос, вкладки приватных окон и закладки.
  const ITEMS: Suggestion[] = [
    { id: '1', kind: 'search', title: 'север', url: '', favicon: null },
    { id: '2', kind: 'tab', title: 'Aurora — путешествия на север', url: 'https://aurora-travel.com/tours', favicon: null },
    { id: '3', kind: 'bookmark', title: 'Север: что взять с собой', url: 'https://notes.example.org/north', favicon: null },
  ]
  const VIEWS = [
    ['page', 'Сайт'],
    ['newtab', 'Новая вкладка'],
    ['close', 'Закрытие окна'],
    ['ai', 'Панель ИИ'],
    ['star', 'Звёздочка'],
    ['suggest', 'Подсказки'],
  ]
  const FINDS = [
    ['', 'закрыт'],
    ['empty', 'пусто'],
    ['searching', 'ищет'],
    ['some', '3 из 17'],
    ['none', 'не найдено'],
    ['many', 'очень много'],
  ]
</script>

{#snippet findSlot()}
  <FindBar
    {query}
    {result}
    floating={place === 'float'}
    onquery={(q) => {
      query = q
      result = q ? { current: 1, total: 17, final: true } : null
    }}
    onstep={step}
    onclose={() => (find = '')}
  />
{/snippet}
{#snippet prompt()}
  <PermissionPrompt
    request={{ id: 'r', host: 'meet.aurora-travel.com', kinds: ['camera', 'microphone'] }}
    ondecide={() => (asking = false)}
  />
{/snippet}
{#snippet marks()}
  {#if capture}<CaptureMark camera microphone onclick={() => (last = 'меню камеры')} />{/if}
{/snippet}
{#snippet tools()}
  <DownloadsButton list={downloads} onclick={() => (last = 'загрузки')} />
{/snippet}

<div class="preview">
  <div class="controls">
    <strong>Приватное окно и поиск</strong>
    <label><input type="checkbox" bind:checked={isPrivate} /> Приватное</label>
    <label>Вид
      <select bind:value={view}>{#each VIEWS as [id, name] (id)}<option value={id}>{name}</option>{/each}</select>
    </label>
    <label>Поиск
      <select
        value={find}
        onchange={(e) => {
          find = e.currentTarget.value
          query = find === 'empty' ? '' : 'север'
          result = RESULTS[find] ?? null
        }}>{#each FINDS as [id, name] (id)}<option value={id}>{name}</option>{/each}</select
      >
    </label>
    <label>Место
      <select bind:value={place}><option value="bar">в полосе</option><option value="float">окошко</option></select>
    </label>
    <label>Тема
      <select bind:value={mode}><option value="dark">Тёмная</option><option value="light">Светлая</option></select>
    </label>
    <label>Палитра
      <select bind:value={palette}>{#each PALETTES as p (p.id)}<option value={p.id}>{p.name}</option>{/each}</select>
    </label>
    <label>Окно
      <select bind:value={width}>{#each [0, 600, 400] as w (w)}<option value={w}>{w || 'вся ширина'}</option>{/each}</select>
    </label>
    <output>{last}</output>
  </div>
  <div class="window" style:width={width ? `${width}px` : '100%'}>
    <BrowserChrome
      tabs={model.tabs}
      groups={[]}
      activeId={model.activeId}
      layout="horizontal"
      sidebarCollapsed={false}
      aiPanelOpen={view === 'ai'}
      privateWindow={isPrivate}
      actions={engine.actions}
      nav={{ prompt: asking ? prompt : undefined, marks, tools, find: find && place === 'bar' ? findSlot : undefined }}
    >
      {#snippet page()}
        <div class="body">
          <div class="content" class:site={view !== 'newtab'}>
            {#if view === 'newtab'}
              <PrivateNewTab go={(url) => (last = url)} />
            {:else}
              Страница сайта: её цвета от приватного окна не зависят.
            {/if}
          </div>
          {#if view === 'ai'}
            <div class="panel">
              <AiConsent
                source="Anthropic"
                local={params.get('local') === '1'}
                onallow={() => (last = 'включить')}
                onclose={() => (view = 'page')}
              />
            </div>
          {/if}
        </div>
      {/snippet}
    </BrowserChrome>
    {#if find && place === 'float'}
      <div class="below right">{@render findSlot()}</div>
    {/if}
    {#if view === 'star'}
      <div class="below right">
        <BookmarkPopover
          draft={{ id: 'x', parent: null, title: site.title, url: site.url }}
          folders={[{ id: null, title: 'Закладки', depth: 0 }]}
          onsave={() => (view = 'page')}
          onremove={() => (view = 'page')}
          onclose={() => (view = 'page')}
        />
      </div>
    {:else if view === 'suggest'}
      <div class="below field">
        <SuggestionList items={ITEMS} query="сев" selected={1} engine="Google" onpick={(i) => (last = i.title)} />
      </div>
    {/if}
  </div>
</div>

{#if view === 'close' && question}
  <div class="settings">
    <Dialog title={question.title} onclose={() => (view = 'page')}>
      <p class="question">{question.text}</p>
      <div class="actions">
        <button type="button" class="btn" onclick={() => (last = 'закрыто')}>{question.close}</button>
        <!-- svelte-ignore a11y_autofocus -->
        <button type="button" class="btn primary" autofocus onclick={() => (view = 'page')}>{question.stay}</button>
      </div>
    </Dialog>
  </div>
{/if}

<style>
  .preview {
    display: flex;
    flex-direction: column;
    height: 100vh;
  }

  .controls {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-1) var(--space-3);
    padding: var(--space-2) var(--space-4);
    background: var(--bg);
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  .window {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow: hidden;
  }

  .body {
    position: relative;
    display: flex;
    height: 100%;
  }

  .content {
    flex: 1;
    min-width: 0;
    overflow: auto;
  }

  .site {
    padding: var(--space-10);
    color: var(--text-muted);
  }

  /* Поверх страницы: в узком окне панель закрывает её целиком. */
  .panel {
    position: absolute;
    inset: 0 0 0 auto;
    width: min(380px, 100%);
    border-left: 1px solid var(--border);
  }

  .below {
    position: absolute;
    top: 85px;
    max-width: calc(100% - 16px);
  }

  .right {
    right: 8px;
  }

  .field {
    right: 44px;
    left: 104px;
  }

  .question {
    margin: 0;
    color: var(--text-secondary);
    overflow-wrap: anywhere;
  }
</style>
