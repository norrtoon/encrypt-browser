<script lang="ts">
  /*
   * Превью макета вкладок — только для разработки: npm run dev → /#tabs.
   * Параметры в адресе (для скриншотов): #tabs?layout=vertical&width=600&mode=light
   * &palette=emerald&scenario=many&tint=off&collapsed=1&ai=1
   */
  import { onDestroy, tick } from 'svelte'
  import { PALETTES, type PaletteId } from '../../theme/palette'
  import { getTheme, onThemeChange, setTheme, type ThemeMode, type ThemeState } from '../../theme/theme'
  import BrowserChrome from '../BrowserChrome.svelte'
  import Favicon from '../Favicon.svelte'
  import Tab from '../Tab.svelte'
  import { blankTab, TabsModel } from './model.svelte'
  import type { TabLayout } from '../types'
  import { inkOn } from '../siteColor'
  import { urlParts } from '../url'
  import { FakeEngine, scenario, type Scenario } from './fakeEngine.svelte'
  import { site } from './sites'

  const params = new URLSearchParams(location.hash.split('?')[1] ?? '')

  let theme = $state<ThemeState>(getTheme())
  onDestroy(onThemeChange((s) => (theme = s)))

  // Начальные параметры темы из адреса.
  {
    const patch: Parameters<typeof setTheme>[0] = {}
    const mode = params.get('mode')
    if (mode === 'dark' || mode === 'light' || mode === 'system') patch.mode = mode
    const palette = params.get('palette')
    if (PALETTES.some((p) => p.id === palette)) patch.palette = palette as PaletteId
    if (params.get('tint') === 'off') patch.siteTint = false
    if (Object.keys(patch).length) theme = setTheme(patch)
  }

  let layout = $state<TabLayout>(params.get('layout') === 'vertical' ? 'vertical' : 'horizontal')
  const WIDTHS = [600, 900, 1280, 0] as const
  let width = $state<number>(Number(params.get('width')) || 0)
  const initialScenario: Scenario = (params.get('scenario') as Scenario) || 'default'
  let current = $state<Scenario>(initialScenario)

  function build(name: Scenario) {
    const s = scenario(name)
    const engine = new FakeEngine(new TabsModel(s.tabs, s.groups, s.tabs[s.activeIndex].id))
    engine.sidebarCollapsed = params.get('collapsed') === '1'
    if (params.get('ai') === '1') engine.model.update(engine.model.activeId!, { aiControlled: true })
    return engine
  }

  let chrome: ReturnType<typeof BrowserChrome> | undefined = $state()

  let engine = $state(build(initialScenario))
  // В приложении фокус в адресную строку новой вкладки ставит ядро (FocusAddressBar).
  const actions = $derived({
    ...engine.actions,
    onadd: () => {
      engine.actions.onadd()
      void tick().then(() => chrome?.focusAddress())
    },
  })
  const model = $derived(engine.model)

  function useScenario(name: Scenario) {
    current = name
    engine = build(name)
  }

  const modes: { id: ThemeMode; label: string }[] = [
    { id: 'dark', label: 'Тёмная' },
    { id: 'light', label: 'Светлая' },
    { id: 'system', label: 'Система' },
  ]

  function toggleAi() {
    const t = model.active
    if (t) model.update(t.id, { aiControlled: !t.aiControlled })
  }

  /* Витрина состояний: статичные образцы. */
  const aurora = site('aurora-travel.com')
  const sample = (patch: Parameters<typeof blankTab>[0]) =>
    blankTab({ url: `https://${aurora.host}/`, title: aurora.title, siteColor: aurora.color, ...patch })
  const states = [
    { label: 'Активная', tab: sample({}), active: true },
    { label: 'Неактивная', tab: sample({}), active: false },
    { label: 'Наведение', tab: sample({}), active: false, hover: true },
    { label: 'Загрузка', tab: sample({ loading: true }), active: false },
    { label: 'Звук', tab: sample({ audible: true }), active: false },
    { label: 'Без звука', tab: sample({ audible: true, muted: true }), active: false },
    { label: 'ИИ управляет', tab: sample({ aiControlled: true }), active: false },
    { label: 'ИИ, активная', tab: sample({ aiControlled: true }), active: true },
    { label: 'Без цвета сайта', tab: blankTab({ url: 'https://notes.example.org/', title: 'Заметки' }), active: false },
    { label: 'Новая вкладка', tab: blankTab(), active: false },
  ]
  const pinnedStates = [
    { label: 'Закреплённая', tab: sample({ pinned: true }), active: false },
    { label: 'Закреплённая, активная', tab: sample({ pinned: true }), active: true },
    { label: 'Закреплённая, ИИ', tab: sample({ pinned: true, aiControlled: true }), active: false },
  ]

  const activeParts = $derived(model.active ? urlParts(model.active.url) : null)
</script>

<div class="preview">
  <header class="controls">
    <strong>Encrypt · макет вкладок</strong>

    <div class="seg" role="radiogroup" aria-label="Вид вкладок">
      <button type="button" role="radio" aria-checked={layout === 'horizontal'} onclick={() => (layout = 'horizontal')}
        >Горизонтальные</button
      >
      <button type="button" role="radio" aria-checked={layout === 'vertical'} onclick={() => (layout = 'vertical')}
        >Вертикальные</button
      >
    </div>

    <div class="seg" role="radiogroup" aria-label="Ширина окна">
      {#each WIDTHS as w (w)}
        <button type="button" role="radio" aria-checked={width === w} onclick={() => (width = w)}
          >{w ? `${w}px` : 'Вся ширина'}</button
        >
      {/each}
    </div>

    <div class="seg" role="radiogroup" aria-label="Сценарий">
      <button type="button" role="radio" aria-checked={current === 'default'} onclick={() => useScenario('default')}
        >Обычный</button
      >
      <button type="button" role="radio" aria-checked={current === 'many'} onclick={() => useScenario('many')}
        >Много вкладок</button
      >
      <button type="button" role="radio" aria-checked={current === 'loading'} onclick={() => useScenario('loading')}
        >Загрузка</button
      >
      <button type="button" role="radio" aria-checked={current === 'settings'} onclick={() => useScenario('settings')}
        >Настройки</button
      >
    </div>

    <div class="swatches" role="radiogroup" aria-label="Палитра">
      {#each PALETTES as p (p.id)}
        <button
          type="button"
          class="swatch"
          role="radio"
          aria-checked={!theme.customAccent && theme.palette === p.id}
          aria-label={p.name}
          title={p.name}
          style:--sw={p.accent}
          onclick={() => setTheme({ palette: p.id, customAccent: null })}
        ></button>
      {/each}
    </div>

    <div class="seg" role="radiogroup" aria-label="Тема">
      {#each modes as m (m.id)}
        <button type="button" role="radio" aria-checked={theme.mode === m.id} onclick={() => setTheme({ mode: m.id })}
          >{m.label}</button
        >
      {/each}
    </div>

    <button type="button" class="chip" aria-pressed={theme.siteTint} onclick={() => setTheme({ siteTint: !theme.siteTint })}
      >Окраска под сайт</button
    >
    <button type="button" class="chip" aria-pressed={model.active?.aiControlled ?? false} onclick={toggleAi}
      >ИИ управляет активной</button
    >
    <button
      type="button"
      class="chip"
      aria-pressed={theme.powerSaving}
      onclick={() => setTheme({ powerSaving: !theme.powerSaving })}>Экономия</button
    >
  </header>

  <p class="hint">
    Клик — выбрать, перетаскивание — порядок, средняя кнопка или × — закрыть. С клавиатуры: ←/→ (↑/↓ в
    боковой панели), Home/End, Delete, Alt+Shift+стрелка — перенести. {#if engine.lastAction}<span class="last"
        >Действие: {engine.lastAction}</span
      >{/if}
  </p>

  <div class="stage">
    <div class="window" style:width={width ? `${width}px` : '100%'}>
      <div class="traffic" aria-hidden="true"><span></span><span></span><span></span></div>
      <BrowserChrome
        bind:this={chrome}
        tabs={model.tabs}
        groups={model.groups}
        activeId={model.activeId}
        {layout}
        sidebarCollapsed={engine.sidebarCollapsed}
        aiPanelOpen={engine.aiPanelOpen}
        {actions}
      >
        {#snippet page()}
          {#if model.active?.url && activeParts}
            <article
              class="site"
              style:--site={model.active.siteColor ?? 'var(--surface-raised)'}
              style:--site-ink={inkOn(model.active.siteColor) ?? 'var(--text)'}
            >
              <div class="site-hero">
                <Favicon url={model.active.url} color={model.active.siteColor} />
                <span>{activeParts.host}</span>
              </div>
              <div class="site-body">
                <h1>{model.active.title || activeParts.host}</h1>
                <p class="muted">Фиктивная страница. В приложении здесь будет вьюшка сайта CEF.</p>
                <div class="blocks">
                  <span></span><span></span><span></span><span></span><span></span><span></span>
                </div>
              </div>
            </article>
          {:else}
            <div class="newtab">
              <h1>Новая вкладка</h1>
              <p class="muted">Введите адрес или запрос в адресной строке и нажмите Enter.</p>
            </div>
          {/if}
        {/snippet}
      </BrowserChrome>
    </div>
  </div>

  <section>
    <h2>Состояния вкладок</h2>
    <div class="states">
      {#each states as s (s.label)}
        <figure>
          <div class="sample strip-sample"><Tab tab={s.tab} active={s.active} hover={s.hover} /></div>
          <div class="sample row-sample"><Tab tab={s.tab} active={s.active} hover={s.hover} variant="row" /></div>
          <figcaption>{s.label}</figcaption>
        </figure>
      {/each}
      {#each pinnedStates as s (s.label)}
        <figure>
          <div class="sample pin-sample"><Tab tab={s.tab} active={s.active} variant="pinned" /></div>
          <figcaption>{s.label}</figcaption>
        </figure>
      {/each}
    </div>
  </section>
</div>

<style>
  .preview {
    min-height: 100%;
    padding: var(--space-4) var(--space-6) var(--space-10);
    background: var(--bg);
    color: var(--text);
  }

  .controls {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-3);
  }

  .seg {
    display: flex;
    padding: 2px;
    border-radius: var(--radius-sm);
    background: var(--fill-hover);
  }

  .seg button,
  .chip {
    padding: var(--space-1) var(--space-2);
    border: 0;
    border-radius: var(--radius-xs);
    background: transparent;
    color: var(--text-secondary);
    font: inherit;
  }

  .seg button[aria-checked='true'] {
    background: var(--surface-raised);
    color: var(--text);
    box-shadow: var(--shadow-sm);
  }

  .chip {
    border: 1px solid var(--border);
  }

  .chip[aria-pressed='true'] {
    border-color: var(--accent-border);
    background: var(--accent-soft);
    color: var(--accent-text);
  }

  button:focus-visible {
    outline: 2px solid var(--focus-ring);
    outline-offset: 2px;
  }

  .swatches {
    display: flex;
    gap: var(--space-1);
  }

  /* Образец палитры — цвет из данных палитры, как в превью тем. */
  .swatch {
    width: 18px;
    height: 18px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-full);
    background: var(--sw);
  }

  .swatch[aria-checked='true'] {
    box-shadow:
      0 0 0 2px var(--bg),
      0 0 0 4px var(--accent-text);
  }

  .hint {
    margin: var(--space-3) 0;
    color: var(--text-muted);
  }

  .last {
    margin-left: var(--space-2);
    color: var(--accent-text);
  }

  .stage {
    display: flex;
    justify-content: center;
    padding: var(--space-4);
    border-radius: var(--radius-lg);
    background: var(--fill-hover);
  }

  .window {
    position: relative;
    max-width: 100%;
    height: 620px;
    overflow: hidden;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-lg);
  }

  /* Заглушка «светофора»: в приложении его рисует macOS. */
  .traffic {
    position: absolute;
    top: 14px;
    left: 14px;
    z-index: 5;
    display: flex;
    gap: 8px;
    pointer-events: none;
  }

  .traffic span {
    width: 12px;
    height: 12px;
    border-radius: var(--radius-full);
    background: var(--border-strong);
  }

  .site {
    min-height: 100%;
  }

  .site-hero {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    height: 120px;
    padding: 0 var(--space-6);
    background: var(--site);
    color: var(--site-ink);
    font-weight: var(--weight-semibold);
  }

  .site-body {
    padding: var(--space-6);
  }

  .site-body h1,
  .newtab h1 {
    margin: 0 0 var(--space-2);
    font: var(--weight-semibold) var(--text-xl) / var(--leading-tight) var(--font-display);
  }

  .muted {
    color: var(--text-muted);
  }

  .blocks {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(180px, 1fr));
    gap: var(--space-3);
    margin-top: var(--space-6);
  }

  .blocks span {
    height: 96px;
    border-radius: var(--radius);
    background: var(--surface-raised);
  }

  .newtab {
    display: grid;
    place-content: center;
    min-height: 100%;
    text-align: center;
  }

  h2 {
    margin: var(--space-8) 0 var(--space-3);
    font: var(--weight-semibold) var(--text-lg) / var(--leading-tight) var(--font-display);
  }

  .states {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
    gap: var(--space-3);
  }

  figure {
    margin: 0;
    padding: var(--space-3);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--panel);
  }

  figcaption {
    margin-top: var(--space-2);
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  .sample {
    display: flex;
  }

  .sample + .sample {
    margin-top: var(--space-1);
  }

  .strip-sample > :global(.tab),
  .row-sample > :global(.tab) {
    flex: 1;
  }

  .pin-sample > :global(.tab) {
    width: 44px;
    height: 40px;
  }
</style>
