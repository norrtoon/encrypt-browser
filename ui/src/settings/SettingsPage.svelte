<script lang="ts">
  /*
   * Экран настроек: разделы слева (в узком окне сверху), содержимое справа.
   * При поиске показываются подходящие настройки из всех разделов сразу.
   */
  import './settings.css'
  import type { ThemeMode } from '../theme/theme'
  import Choices from './Choices.svelte'
  import Dialog from './Dialog.svelte'
  import EngineDialog from './EngineDialog.svelte'
  import EngineList from './EngineList.svelte'
  import PalettePicker from './PalettePicker.svelte'
  import Row from './Row.svelte'
  import { availableSections, searchSections, type Item, type SectionId } from './sections'
  import type { SitePermissions } from '../permissions/types'
  import SitePermissionList from './SitePermissionList.svelte'
  import Switch from './Switch.svelte'
  import {
    isDefault,
    type EngineOption,
    type Features,
    type SettingsActions,
    type SettingsValues,
    type TabLayout,
    type WallpaperId,
  } from './types'

  let {
    values,
    engines,
    features,
    wallpaperUrl = null,
    sites = [],
    section = 'search',
    actions,
  }: {
    values: SettingsValues
    /** Встроенные поисковики. */
    engines: readonly EngineOption[]
    features: Features
    /** Картинка пользователя для образца, если она есть. */
    wallpaperUrl?: string | null
    /** Сайты, которым уже ответили. */
    sites?: SitePermissions[]
    /** С какого раздела открыть. */
    section?: SectionId
    actions: SettingsActions
  } = $props()

  const sections = $derived(availableSections(features))
  // svelte-ignore state_referenced_locally
  let picked = $state<SectionId>(section)
  const current = $derived(sections.find((s) => s.id === picked) ?? sections[0])

  let query = $state('')
  const searching = $derived(query.trim() !== '')
  const shown = $derived(searching ? searchSections(sections, query) : [current])
  const found = $derived(shown.reduce((n, s) => n + s.items.length, 0))

  let editing = $state<{ engine: EngineOption | null } | null>(null)
  let resetting = $state(false)
  let resetDone = $state(false)
  let file = $state<HTMLInputElement>()
  let main: HTMLElement

  export function open(id: SectionId) {
    picked = id
    query = ''
    resetDone = false
    main.scrollTop = 0
  }

  const MODES: { id: ThemeMode; name: string }[] = [
    { id: 'dark', name: 'Тёмный' },
    { id: 'light', name: 'Светлый' },
    { id: 'system', name: 'Как в системе' },
  ]
  const LAYOUTS: { id: TabLayout; name: string }[] = [
    { id: 'horizontal', name: 'Сверху' },
    { id: 'vertical', name: 'Сбоку' },
  ]
  const WALLPAPERS = $derived<{ id: WallpaperId; name: string }[]>([
    { id: 'aurora', name: 'Сияние' },
    { id: 'dusk', name: 'Сумерки' },
    { id: 'mist', name: 'Дымка' },
    { id: 'none', name: 'Без обоев' },
    ...(features.customWallpaper && wallpaperUrl ? [{ id: 'custom' as const, name: 'Своя картинка' }] : []),
  ])
</script>

{#snippet setting(item: Item)}
  {#if item.id === 'engine'}
    <Row title={item.title} hint="Ищет запросы из адресной строки и с новой вкладки" stacked>
      <EngineList label={item.title} {engines} selected={values.engine} onselect={(engine) => actions.onchange({ engine })} />
    </Row>
  {:else if item.id === 'networkSuggestions'}
    <Row title={item.title} hint="При наборе в адресной строке текст отправляется выбранному поисковику. Доступно для Google, DuckDuckGo, Яндекса и Brave. В приватных окнах отключено.">
      <Switch label={item.title} checked={values.networkSuggestions} onchange={(networkSuggestions) => actions.onchange({ networkSuggestions })} />
    </Row>
  {:else if item.id === 'customEngines'}
    <Row title={item.title} hint="Любой сайт с поиском: нужен адрес его страницы результатов" stacked>
      {#if values.customEngines.length}
        <EngineList
          label={item.title}
          engines={values.customEngines}
          selected={values.engine}
          onselect={(engine) => actions.onchange({ engine })}
          onedit={(engine) => (editing = { engine })}
        />
      {/if}
      <button type="button" class="btn add" onclick={() => (editing = { engine: null })}>Добавить поисковик</button>
    </Row>
  {:else if item.id === 'mode'}
    <Row title={item.title}>
      <div class="seg" role="radiogroup" aria-label={item.title}>
        {#each MODES as m (m.id)}
          <label class:on={values.mode === m.id}>
            <input
              type="radio"
              name="mode"
              checked={values.mode === m.id}
              onchange={() => actions.onchange({ mode: m.id })}
            />{m.name}
          </label>
        {/each}
      </div>
    </Row>
  {:else if item.id === 'palette'}
    <Row title={item.title} stacked>
      <PalettePicker
        palette={values.palette}
        customAccent={values.customAccent}
        onchange={actions.onchange}
        onpreview={actions.onpreview}
      />
    </Row>
  {:else if item.id === 'siteTint'}
    <Row title={item.title} hint="Панель вкладок слегка окрашивается в цвет открытого сайта">
      <Switch label={item.title} checked={values.siteTint} onchange={(siteTint) => actions.onchange({ siteTint })} />
    </Row>
  {:else if item.id === 'transparency'}
    <Row title={item.title} hint="Сквозь панели немного видно рабочий стол">
      <Switch
        label={item.title}
        checked={values.transparency}
        onchange={(transparency) => actions.onchange({ transparency })}
      />
    </Row>
  {:else if item.id === 'tabLayout'}
    <Row title={item.title} stacked>
      <Choices
        label={item.title}
        options={LAYOUTS}
        value={values.tabLayout}
        onselect={(tabLayout) => actions.onchange({ tabLayout })}
      >
        {#snippet picture(id: TabLayout)}
          <span class="scheme {id}"><span class="bar"><i></i><i></i><i></i></span><span class="body"></span></span>
        {/snippet}
      </Choices>
    </Row>
  {:else if item.id === 'wallpaper'}
    <Row title={item.title} stacked>
      <Choices
        label={item.title}
        options={WALLPAPERS}
        value={values.wallpaper}
        onselect={(wallpaper) => actions.onchange({ wallpaper })}
      >
        {#snippet picture(id: WallpaperId)}
          <span
            class="wall {id}"
            style:background-image={id === 'custom' && wallpaperUrl ? `url("${wallpaperUrl}")` : undefined}
          ></span>
        {/snippet}
      </Choices>
      {#if features.customWallpaper}
        <button type="button" class="btn add" onclick={() => file?.click()}
          >{wallpaperUrl ? 'Выбрать другую картинку' : 'Выбрать свою картинку'}</button
        >
        <input
          bind:this={file}
          type="file"
          accept="image/*"
          hidden
          onchange={(e) => {
            const picked = e.currentTarget.files?.[0]
            if (picked) actions.onpickwallpaper(picked)
            e.currentTarget.value = ''
          }}
        />
      {/if}
    </Row>
  {:else if item.id === 'showSites'}
    <Row title={item.title} hint="Плитки под строкой поиска. Сами сайты меняются на новой вкладке">
      <Switch label={item.title} checked={values.showSites} onchange={(showSites) => actions.onchange({ showSites })} />
    </Row>
  {:else if item.id === 'permissions'}
    <Row title={item.title} hint="Что вы разрешили и запретили. Остальные сайты спросят сами" stacked>
      <SitePermissionList
        {sites}
        onchange={(host, kind, value) => actions.onpermission?.(host, kind, value)}
        onforget={(host) => actions.onforgetsite?.(host)}
      />
    </Row>
  {:else if item.id === 'reset'}
    {@const pristine = isDefault(values)}
    <Row
      title={item.title}
      hint={pristine
        ? 'Во всех разделах всё и так по умолчанию'
        : 'Сбросит все разделы, а не только внешний вид. Свои поисковики, картинка обоев и частые сайты останутся'}
    >
      <button type="button" class="btn" aria-disabled={pristine} onclick={() => (resetting = !pristine)}>Сбросить…</button>
    </Row>
  {/if}
{/snippet}

<div class="settings">
  <div class="layout">
  <nav aria-label="Разделы настроек">
    <h1>Настройки</h1>
    <input
      type="search"
      placeholder="Найти настройку"
      aria-label="Найти настройку"
      bind:value={query}
      onkeydown={(e) => {
        if (e.key === 'Escape' && query) {
          e.preventDefault()
          query = ''
        }
      }}
    />
    <ul>
      {#each sections as s (s.id)}
        <li>
          <button type="button" aria-current={!searching && s.id === current.id ? 'page' : undefined} onclick={() => open(s.id)}
            >{s.title}</button
          >
        </li>
      {/each}
    </ul>
  </nav>

  <main bind:this={main}>
    <div class="content">
      {#each shown as s (s.id)}
        <section aria-labelledby="settings-{s.id}">
          <h2 id="settings-{s.id}">{s.title}</h2>
          {#each s.items as item (item.id)}{@render setting(item)}{/each}
        </section>
      {:else}
        <div class="nothing">
          <h2>Ничего не нашлось</h2>
          <p>Попробуйте другое слово, например «тема» или «поиск».</p>
          <button type="button" class="btn" onclick={() => (query = '')}>Показать все настройки</button>
        </div>
      {/each}
    </div>
  </main>
  </div>

  <div class="sr-only" role="status">
    {searching ? `Найдено настроек: ${found}` : resetDone ? 'Настройки возвращены к значениям по умолчанию' : ''}
  </div>

  {#if editing}
    <EngineDialog
      engine={editing.engine}
      isSelected={editing.engine?.id === values.engine}
      onsave={actions.onsaveengine}
      ondelete={actions.ondeleteengine}
      onclose={() => (editing = null)}
    />
  {/if}
  {#if resetting}
    <Dialog title="Вернуть все настройки по умолчанию?" onclose={() => (resetting = false)}>
      <p class="warn">
        Это касается всех разделов, а не только внешнего вида: поисковик, оформление{features.verticalTabs
          ? ', расположение вкладок'
          : ''} и вид новой вкладки станут такими, как при первом запуске. Свои поисковики, картинка обоев и частые сайты
        останутся.
      </p>
      <div class="actions">
        <!-- Первая кнопка получает фокус: случайный Enter ничего не сбросит. -->
        <button type="button" class="btn" onclick={() => (resetting = false)}>Отмена</button>
        <button
          type="button"
          class="btn danger"
          onclick={() => {
            actions.onreset()
            resetting = false
            resetDone = true
          }}>Сбросить</button
        >
      </div>
    </Dialog>
  {/if}
</div>

<style>
  .settings {
    container: settings / inline-size;
    height: 100%;
    background: var(--bg);
    color: var(--text);
    cursor: default;
  }

  .layout {
    display: grid;
    grid-template-rows: minmax(0, 1fr);
    grid-template-columns: 240px minmax(0, 1fr);
    height: 100%;
  }

  nav {
    padding: var(--space-8) var(--space-4) var(--space-4) var(--space-5);
    overflow-y: auto;
  }

  h1 {
    margin: 0 0 var(--space-4);
    padding: 0 var(--space-3);
    font: var(--weight-semibold) var(--text-xl) / var(--leading-tight) var(--font-display);
  }

  ul {
    display: grid;
    gap: 2px;
    margin: var(--space-4) 0 0;
    padding: 0;
    list-style: none;
  }

  li button {
    width: 100%;
    min-height: 32px;
    padding: 0 var(--space-3);
    border: 0;
    border-radius: var(--radius);
    background: transparent;
    color: var(--text-secondary);
    font: inherit;
    text-align: left;
    white-space: nowrap;
  }

  li button:hover {
    background: var(--fill-hover);
    color: var(--text);
  }

  li button[aria-current] {
    background: var(--accent-soft);
    color: var(--accent-text);
    font-weight: var(--weight-medium);
  }

  main {
    padding: var(--space-8) var(--space-8) var(--space-10);
    overflow-y: auto;
  }

  .content {
    max-width: 640px;
  }

  section + section {
    margin-top: var(--space-8);
  }

  h2 {
    margin: 0;
    font: var(--weight-semibold) var(--text-lg) / var(--leading-tight) var(--font-display);
  }

  .nothing p,
  .warn {
    margin: var(--space-2) 0 var(--space-4);
    color: var(--text-secondary);
    text-wrap: pretty;
  }

  .warn {
    margin: 0;
  }

  .add {
    margin-top: var(--space-3);
  }

  .seg {
    display: flex;
    padding: 2px;
    border-radius: var(--radius);
    background: var(--fill-hover);
  }

  .seg label {
    position: relative;
    flex: 1;
    padding: 5px var(--space-3);
    border-radius: var(--radius-sm);
    color: var(--text-secondary);
    text-align: center;
    white-space: nowrap;
  }

  .seg input {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    margin: 0;
    opacity: 0;
  }

  .seg .on {
    background: var(--accent-soft);
    color: var(--accent-text);
    font-weight: var(--weight-medium);
  }

  .seg label:has(:focus-visible) {
    outline: 2px solid var(--focus-ring);
  }

  /* Схемы расположения вкладок */
  .scheme {
    display: flex;
    gap: 6px;
    height: 100%;
    padding: 8px;
    background: var(--surface);
  }

  .scheme.horizontal {
    flex-direction: column;
  }

  .bar {
    display: flex;
    gap: 4px;
  }

  .vertical .bar {
    flex-direction: column;
    width: 26px;
  }

  .bar i {
    width: 24px;
    height: 8px;
    border-radius: var(--radius-xs);
    background: var(--border-strong);
  }

  .bar i:first-child {
    background: var(--accent);
  }

  .body {
    flex: 1;
    border-radius: var(--radius-xs);
    background: var(--fill-active);
  }

  /* Образцы обоев: те же градиенты, что в newtab/Wallpaper.svelte. */
  .wall {
    display: block;
    height: 100%;
    background: var(--bg);
  }

  .wall.aurora {
    background:
      radial-gradient(55% 45% at 12% 8%, color-mix(in srgb, var(--accent) 28%, transparent), transparent 70%),
      radial-gradient(45% 40% at 92% 18%, color-mix(in srgb, var(--ai) 20%, transparent), transparent 70%),
      radial-gradient(70% 55% at 50% 105%, color-mix(in srgb, var(--accent-2) 24%, transparent), transparent 70%),
      var(--bg);
  }

  .wall.dusk {
    background: linear-gradient(
      165deg,
      color-mix(in srgb, var(--accent-2) 28%, var(--bg)) 0%,
      color-mix(in srgb, var(--accent) 20%, var(--bg)) 35%,
      var(--bg) 75%
    );
  }

  .wall.mist {
    background:
      radial-gradient(80% 60% at 50% 0%, color-mix(in srgb, var(--accent) 20%, transparent), transparent 75%), var(--bg);
  }

  .wall.custom {
    background-position: center;
    background-size: cover;
  }

  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }

  /* Узкое окно: разделы сверху, в строку с переносом. */
  @container settings (max-width: 680px) {
    .layout {
      grid-template-rows: auto minmax(0, 1fr);
      grid-template-columns: minmax(0, 1fr);
    }

    nav {
      padding: var(--space-4) var(--space-4) var(--space-2);
      border-bottom: 1px solid var(--border);
      overflow: visible;
    }

    h1 {
      margin-bottom: var(--space-3);
      padding: 0;
    }

    ul {
      display: flex;
      flex-wrap: wrap;
      margin-top: var(--space-2);
    }

    li button {
      padding: 0 var(--space-2);
    }

    main {
      padding: var(--space-5) var(--space-4) var(--space-8);
    }
  }
</style>
