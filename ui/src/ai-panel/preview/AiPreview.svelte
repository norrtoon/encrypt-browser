<script lang="ts">
  /*
   * Превью панели ИИ, только для разработки: npm run dev → /#ai.
   * Параметры в адресе (для скриншотов): #ai?state=purchase&mode=light&palette=emerald&window=600
   */
  import { onDestroy } from 'svelte'
  import { PALETTES, type PaletteId } from '../../theme/palette'
  import { getTheme, onThemeChange, setTheme, type ThemeMode, type ThemeState } from '../../theme/theme'
  import AiDock, { DEFAULT_WIDTH } from '../AiDock.svelte'
  import AiPanel from '../AiPanel.svelte'
  import Icon from '../Icon.svelte'
  import type { ErrorKind } from '../types'
  import { ERRORS, FakeAi, STATES, type PreviewState } from './fakeAi.svelte'
  import { PAGE, SUGGESTIONS, SUGGESTIONS_NO_PAGE } from './samples'

  const params = new URLSearchParams(location.hash.split('?')[1] ?? '')

  let theme = $state<ThemeState>(getTheme())
  onDestroy(onThemeChange((s) => (theme = s)))
  {
    const mode = params.get('mode')
    if (mode === 'dark' || mode === 'light' || mode === 'system') setTheme({ mode })
    const palette = PALETTES.find((p) => p.id === params.get('palette'))
    if (palette) setTheme({ palette: palette.id as PaletteId })
  }

  const KINDS = Object.keys(ERRORS) as ErrorKind[]
  let errorKind = $state<ErrorKind>(KINDS.find((k) => k === params.get('kind')) ?? 'unavailable')
  const start: PreviewState =
    params.get('state') === 'error' ? 'error' : (STATES.find(([id]) => id === params.get('state'))?.[0] ?? 'empty')
  let current = $state<PreviewState>(start)
  let windowWidth = $state(Number(params.get('window')) || 0)
  let width = $state(DEFAULT_WIDTH)
  let open = $state(true)

  const create = (state: PreviewState) => {
    const next = new FakeAi(state, errorKind, params.get('model') ?? undefined)
    next.onclose = () => (open = false)
    return next
  }
  let ai = $state.raw(create(start))
  onDestroy(() => ai.destroy())

  function show(state: PreviewState) {
    ai.destroy()
    current = state
    ai = create(state)
    open = true
  }

  const controlled = $derived(ai.run === 'acting' || ai.run === 'confirming')
  const MODES: [ThemeMode, string][] = [
    ['dark', 'Тёмная'],
    ['light', 'Светлая'],
    ['system', 'Система'],
  ]
</script>

<div class="preview">
  <div class="controls">
    <strong>Панель ИИ</strong>
    <label>
      Состояние
      <select value={current} onchange={(e) => show(e.currentTarget.value as PreviewState)}>
        {#each STATES as [id, label] (id)}<option value={id}>{label}</option>{/each}
        <option value="error">Ошибка</option>
      </select>
    </label>
    {#if current === 'error'}
      <label>
        Вид
        <select
          value={errorKind}
          onchange={(e) => {
            errorKind = e.currentTarget.value as ErrorKind
            show('error')
          }}
        >
          {#each KINDS as kind (kind)}<option value={kind}>{kind}</option>{/each}
        </select>
      </label>
    {/if}
    <label>
      Тема
      <select value={theme.mode} onchange={(e) => setTheme({ mode: e.currentTarget.value as ThemeMode })}>
        {#each MODES as [id, label] (id)}<option value={id}>{label}</option>{/each}
      </select>
    </label>
    <label>
      Палитра
      <select value={theme.palette} onchange={(e) => setTheme({ palette: e.currentTarget.value as PaletteId })}>
        {#each PALETTES as p (p.id)}<option value={p.id}>{p.name}</option>{/each}
      </select>
    </label>
    <label>
      Окно
      <select bind:value={windowWidth}>
        <option value={0}>вся ширина</option>
        <option value={900}>900</option>
        <option value={600}>600</option>
        <option value={400}>400</option>
      </select>
    </label>
    <label>
      <input
        type="checkbox"
        checked={theme.powerSaving}
        onchange={(e) => setTheme({ powerSaving: e.currentTarget.checked })}
      /> Экономия
    </label>
    <button type="button" aria-pressed={open} onclick={() => (open = !open)}>{open ? 'Скрыть' : 'Открыть'} панель</button>
    <span class="last" role="status">{ai.last}</span>
  </div>

  <div class="window" style:width={windowWidth ? `${windowWidth}px` : '100%'}>
    <AiDock {open} {width} onresize={(w) => (width = w)}>
      {#snippet page()}
        <div class="site">
          <p class="crumb">aurora-travel.example</p>
          <h1>{PAGE.title}</h1>
          <p>Фиктивная страница. Попросите ИИ: «Купи этот тур», «Заполни заявку», «Перейди на сайт с отелями», «Собери цены скриптом».</p>
          <div class="blocks"><span></span><span></span><span></span><span></span><span></span><span></span></div>
        </div>
        {#if controlled}
          <!-- Рамка и плашка над страницей — как в макете вкладок (chrome/BrowserChrome). -->
          <div class="frame"></div>
          <div class="banner">
            <Icon name="sparkle" size={12} />ИИ управляет вкладкой
            <button type="button" onclick={() => ai.stop()}>Остановить</button>
          </div>
        {/if}
      {/snippet}
      {#snippet panel()}
        {#key ai}
          <AiPanel
            models={ai.models}
            modelId={ai.modelId}
            chats={ai.chats}
            chatId={ai.chatId}
            messages={ai.messages}
            run={ai.run}
            context={ai.context}
            suggestions={ai.context.enabled ? SUGGESTIONS : SUGGESTIONS_NO_PAGE}
            long={ai.long}
            actions={ai.actions}
            initialForm={current === 'connect'}
          />
        {/key}
      {/snippet}
    </AiDock>
  </div>
</div>

<style>
  .preview {
    display: flex;
    flex-direction: column;
    height: 100%;
    background: var(--bg);
  }

  .controls {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2) var(--space-4);
    padding: var(--space-2) var(--space-4);
    border-bottom: 1px solid var(--border);
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  .controls strong {
    color: var(--text);
  }

  .controls :is(select, button) {
    padding: 2px var(--space-2);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-sm);
    background: var(--surface-raised);
    color: var(--text);
    font: inherit;
  }

  .window {
    flex: 1;
    min-height: 0;
    max-width: 100%;
    margin: 0 auto;
  }

  .site {
    height: 100%;
    padding: var(--space-10) var(--space-8);
    overflow: auto;
    color: var(--text-secondary);
  }

  .site h1 {
    margin: 0 0 var(--space-3);
    color: var(--text);
    font: var(--weight-semibold) 28px / 1.2 var(--font-display);
  }

  .site p {
    max-width: 60ch;
  }

  .crumb {
    color: var(--text-muted);
  }

  .blocks {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(180px, 1fr));
    gap: var(--space-3);
    margin-top: var(--space-6);
  }

  .blocks span {
    height: 110px;
    border-radius: var(--radius);
    background: var(--surface);
  }

  .frame {
    position: absolute;
    inset: 0;
    box-shadow:
      inset 0 0 0 2px var(--ai-border),
      inset 0 0 24px var(--ai-soft);
    pointer-events: none;
  }

  .banner {
    position: absolute;
    top: var(--space-3);
    left: 50%;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-1) var(--space-1) var(--space-1) var(--space-3);
    border: 1px solid var(--ai-border);
    border-radius: var(--radius-full);
    background: var(--surface-overlay);
    box-shadow: var(--shadow), var(--ai-glow);
    color: var(--ai-text);
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    white-space: nowrap;
    transform: translateX(-50%);
  }

  .banner button {
    padding: 2px var(--space-2);
    border: 0;
    border-radius: var(--radius-full);
    background: var(--ai);
    color: var(--on-ai);
    font: inherit;
  }
</style>
