<script lang="ts">
  /*
   * Превью системы тем — только для разработки (npm run dev → /#theme).
   * В сборку не попадает: подключается из main.ts под import.meta.env.DEV.
   */
  import { onDestroy } from 'svelte'
  import { isHex } from '../color'
  import { auditScheme, PALETTES, type PaletteId, type ResolvedMode } from '../palette'
  import {
    getTheme,
    onThemeChange,
    setTheme,
    tokensFor,
    type ThemeMode,
    type ThemeSettings,
    type ThemeState,
  } from '../theme'

  let theme = $state<ThemeState>(getTheme())
  const unsubscribe = onThemeChange((s) => (theme = s))
  onDestroy(unsubscribe)

  let customInput = $state(getTheme().customAccent ?? '#22c55e')
  let customValid = $derived(isHex(customInput))

  const tokens = $derived(tokensFor(theme, theme.resolvedMode))
  const audit = $derived(auditScheme(theme.scheme))
  const colorTokens = $derived(Object.entries(tokens))

  const modes: { id: ThemeMode; label: string }[] = [
    { id: 'dark', label: 'Тёмная' },
    { id: 'light', label: 'Светлая' },
    { id: 'system', label: 'Как в системе' },
  ]

  const nonColor = [
    '--radius-xs', '--radius-sm', '--radius', '--radius-lg',
    '--space-1', '--space-2', '--space-3', '--space-4', '--space-6', '--space-8',
    '--text-xs', '--text-sm', '--text-base', '--text-md', '--text-lg', '--text-xl',
    '--duration-fast', '--duration', '--duration-slow', '--ease',
  ]
  let nonColorValues = $state<[string, string][]>([])
  $effect(() => {
    void theme // пересчитать при смене темы (reduced-motion меняет длительности)
    const cs = getComputedStyle(document.documentElement)
    nonColorValues = nonColor.map((n) => [n, cs.getPropertyValue(n).trim()])
  })

  function pickPalette(id: PaletteId) {
    setTheme({ palette: id, customAccent: null })
  }

  function applyCustom(value: string) {
    customInput = value
    if (isHex(value)) setTheme({ customAccent: value.startsWith('#') ? value : `#${value}` })
  }

  function toggle(key: 'transparency' | 'siteTint' | 'powerSaving') {
    setTheme({ [key]: !theme[key] })
  }

  /** Инлайн-стиль с переменными для мини-карточки любой палитры. */
  function vars(s: ThemeSettings, mode: ResolvedMode): string {
    return Object.entries(tokensFor(s, mode))
      .map(([k, v]) => `${k}:${v}`)
      .join(';')
  }

  const gallery = $derived(
    [
      ...PALETTES.map((p) => ({ name: p.name, settings: { ...theme, palette: p.id, customAccent: null } })),
      ...(theme.customAccent ? [{ name: `Свой ${theme.customAccent}`, settings: { ...theme } }] : []),
    ].flatMap((g) => (['dark', 'light'] as const).map((mode) => ({ ...g, mode, style: vars(g.settings, mode) }))),
  )

  const swatchStyle = (id: PaletteId) => vars({ ...theme, palette: id, customAccent: null }, 'dark')
</script>

<div class="page">
  <header class="panel bar">
    <div class="title">
      <span class="mark" aria-hidden="true">✦</span>
      <strong>Encrypt · темы</strong>
      <span class="muted">превью для разработки</span>
    </div>

    <div class="controls">
      <div class="group" role="radiogroup" aria-label="Палитра">
        {#each PALETTES as p (p.id)}
          <button
            type="button"
            class="swatch"
            style={swatchStyle(p.id)}
            role="radio"
            aria-checked={!theme.customAccent && theme.palette === p.id}
            aria-label={p.name}
            title={p.name}
            onclick={() => pickPalette(p.id)}
          ></button>
        {/each}
      </div>

      <label class="custom" class:active={!!theme.customAccent}>
        <input
          type="color"
          value={customValid ? customInput : '#000000'}
          oninput={(e) => applyCustom(e.currentTarget.value)}
          aria-label="Свой акцент"
        />
        <input
          class="field hex"
          type="text"
          value={customInput}
          aria-invalid={!customValid}
          oninput={(e) => applyCustom(e.currentTarget.value.trim())}
          spellcheck="false"
        />
      </label>

      <div class="segmented" role="radiogroup" aria-label="Режим">
        {#each modes as m (m.id)}
          <button
            type="button"
            role="radio"
            aria-checked={theme.mode === m.id}
            onclick={() => setTheme({ mode: m.id })}>{m.label}</button
          >
        {/each}
      </div>

      <div class="group">
        <button type="button" class="chip" aria-pressed={theme.transparency} onclick={() => toggle('transparency')}
          >Прозрачность</button
        >
        <button type="button" class="chip" aria-pressed={theme.siteTint} onclick={() => toggle('siteTint')}
          >Окраска под сайт</button
        >
        <button type="button" class="chip" aria-pressed={theme.powerSaving} onclick={() => toggle('powerSaving')}
          >Экономия</button
        >
      </div>
    </div>
  </header>

  <p class="status muted">
    Режим: {theme.resolvedMode} · цвет ИИ: {theme.scheme.aiChoice.name}{theme.scheme.aiChoice.shifted
      ? ' (сдвинут: акцент близко к бирюзовому)'
      : ''} · контраст: {audit.every((c) => c.pass) ? 'все пары проходят' : 'есть нарушения'}
  </p>

  <section>
    <h2>Компоненты-образцы</h2>
    <div class="samples">
      <div class="card">
        <h3>Текст</h3>
        <p>Основной текст — заголовки и содержимое.</p>
        <p class="secondary">Вторичный текст — подписи и описания.</p>
        <p class="muted">Приглушённый текст — подсказки.</p>
        <p><a href="#theme">Ссылка цветом акцента</a></p>
      </div>

      <div class="card">
        <h3>Кнопки</h3>
        <div class="row">
          <button type="button" class="btn primary">Основная</button>
          <button type="button" class="btn gradient">Градиент</button>
        </div>
        <div class="row">
          <button type="button" class="btn secondary">Вторичная</button>
          <button type="button" class="btn ghost">Призрачная</button>
        </div>
        <input class="field" type="text" placeholder="Поле ввода с фокусом" />
      </div>

      <div class="card ai-card">
        <h3><span class="ai-mark" aria-hidden="true">✦</span> ИИ</h3>
        <p class="secondary">Вкладка под управлением агента: рамка, свечение и значок цвета ИИ.</p>
        <div class="row">
          <button type="button" class="btn ai">Спросить ИИ</button>
          <span class="badge ai-soft">✦ работает</span>
        </div>
      </div>

      <div class="card">
        <h3>Статусы</h3>
        <div class="row wrap">
          <span class="badge success">Готово</span>
          <span class="badge warning">Внимание</span>
          <span class="badge danger">Ошибка</span>
          <span class="badge accent">Акцент</span>
        </div>
        <p class="success-text">Текст успеха</p>
        <p class="warning-text">Текст предупреждения</p>
        <p class="danger-text">Текст ошибки</p>
      </div>

      <div class="card raised">
        <h3>Поверхности</h3>
        <div class="surfaces">
          <div style="background: var(--bg)">bg</div>
          <div style="background: var(--surface)">surface</div>
          <div style="background: var(--surface-raised)">raised</div>
          <div style="background: var(--surface-overlay); box-shadow: var(--shadow-lg)">overlay</div>
        </div>
      </div>
    </div>
  </section>

  <section>
    <h2>Все палитры</h2>
    <div class="gallery">
      {#each gallery as g (g.name + g.mode)}
        <div class="mini" style={g.style}>
          <div class="mini-head">
            <strong>{g.name}</strong>
            <span class="muted">{g.mode === 'dark' ? 'тёмная' : 'светлая'}</span>
          </div>
          <p class="secondary">Вторичный текст</p>
          <div class="row">
            <button type="button" class="btn primary">Кнопка</button>
            <a href="#theme">ссылка</a>
            <span class="ai-mark">✦</span>
          </div>
          <div class="strip">
            <span style="background: var(--accent)"></span>
            <span style="background: var(--accent-2)"></span>
            <span style="background: var(--ai)"></span>
            <span style="background: var(--success)"></span>
            <span style="background: var(--warning)"></span>
            <span style="background: var(--danger)"></span>
          </div>
        </div>
      {/each}
    </div>
  </section>

  <section>
    <h2>Контраст (WCAG)</h2>
    <table>
      <thead><tr><th>Пара (минимум по всем фонам)</th><th>Контраст</th><th>Нужно</th><th></th></tr></thead>
      <tbody>
        {#each audit as c (c.pair)}
          <tr>
            <td>{c.pair}</td>
            <td class="num">{c.ratio.toFixed(2)}</td>
            <td class="num muted">{c.min}</td>
            <td><span class="badge" class:success={c.pass} class:danger={!c.pass}>{c.pass ? 'AA ✓' : 'мало'}</span></td>
          </tr>
        {/each}
      </tbody>
    </table>
  </section>

  <section>
    <h2>Цветовые токены <span class="muted">({colorTokens.length})</span></h2>
    <div class="tokens">
      {#each colorTokens as [name, value] (name)}
        <div class="token">
          <span class="chip-color" style="background: var({name})"></span>
          <code>{name}</code>
          <code class="muted value" title={value}>{value}</code>
        </div>
      {/each}
    </div>
  </section>

  <section>
    <h2>Остальные токены</h2>
    <div class="tokens">
      {#each nonColorValues as [name, value] (name)}
        <div class="token">
          <code>{name}</code>
          <code class="muted value">{value}</code>
        </div>
      {/each}
    </div>
  </section>
</div>

<style>
  .page {
    min-height: 100%;
    padding: var(--space-4) var(--space-6) var(--space-10);
    color: var(--text);
    background: var(--bg);
  }

  h2 {
    margin: var(--space-8) 0 var(--space-3);
    font: var(--weight-semibold) var(--text-lg) / var(--leading-tight) var(--font-display);
  }

  h3 {
    margin: 0 0 var(--space-2);
    font-size: var(--text-md);
    font-weight: var(--weight-semibold);
  }

  p {
    margin: 0 0 var(--space-1);
  }

  a {
    color: var(--accent-text);
    text-decoration: none;
  }

  a:hover {
    text-decoration: underline;
  }

  a:focus-visible,
  button:focus-visible,
  .field:focus-visible {
    outline: 2px solid var(--focus-ring);
    outline-offset: 2px;
  }

  code {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
  }

  .secondary {
    color: var(--text-secondary);
  }

  .muted {
    color: var(--text-muted);
  }

  .success-text {
    color: var(--success-text);
  }

  .warning-text {
    color: var(--warning-text);
  }

  .danger-text {
    color: var(--danger-text);
  }

  .row {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    margin-bottom: var(--space-2);
  }

  .wrap {
    flex-wrap: wrap;
  }

  /* Панель управления */
  .panel {
    background: var(--panel);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow);
  }

  .bar {
    position: sticky;
    top: var(--space-2);
    z-index: 1;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    padding: var(--space-3) var(--space-4);
  }

  .title {
    display: flex;
    align-items: baseline;
    gap: var(--space-2);
  }

  .mark,
  .ai-mark {
    color: var(--ai-text);
  }

  .controls {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-4);
  }

  .group {
    display: flex;
    gap: var(--space-1);
  }

  .swatch {
    width: 22px;
    height: 22px;
    padding: 0;
    border: 2px solid transparent;
    border-radius: var(--radius-full);
    background: var(--accent-gradient);
    background-clip: padding-box;
    cursor: pointer;
    transition: transform var(--duration-fast) var(--ease);
  }

  .swatch:hover {
    transform: scale(1.1);
  }

  .swatch[aria-checked='true'] {
    box-shadow: 0 0 0 2px var(--bg), 0 0 0 4px var(--accent-text);
  }

  .custom {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    padding: 2px;
    border-radius: var(--radius-sm);
  }

  .custom.active {
    box-shadow: 0 0 0 2px var(--accent-text);
  }

  .custom input[type='color'] {
    width: 26px;
    height: 26px;
    padding: 0;
    border: 0;
    background: none;
    cursor: pointer;
  }

  .field.hex {
    width: 84px;
    font-family: var(--font-mono);
  }

  .hex[aria-invalid='true'] {
    border-color: var(--danger-text);
  }

  .segmented {
    display: flex;
    padding: 2px;
    border-radius: var(--radius-sm);
    background: var(--fill-hover);
  }

  .segmented button,
  .chip {
    padding: var(--space-1) var(--space-2);
    border: 0;
    border-radius: var(--radius-xs);
    background: transparent;
    color: var(--text-secondary);
    font: inherit;
    cursor: pointer;
  }

  .segmented button[aria-checked='true'] {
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

  .status {
    margin: var(--space-3) var(--space-1) 0;
  }

  /* Образцы */
  .samples {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
    gap: var(--space-3);
  }

  .card {
    padding: var(--space-4);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--surface);
  }

  .card.raised {
    background: var(--surface-raised);
  }

  .ai-card {
    border-color: var(--ai-border);
    box-shadow: var(--ai-glow);
  }

  .btn {
    padding: 6px 14px;
    border: 1px solid transparent;
    border-radius: var(--radius-sm);
    font: inherit;
    font-weight: var(--weight-medium);
    cursor: pointer;
    transition: transform var(--duration-fast) var(--ease);
  }

  .btn:active {
    transform: scale(0.97);
  }

  .primary {
    background: var(--accent);
    color: var(--on-accent);
  }

  .primary:hover {
    background: var(--accent-hover);
  }

  .primary:active {
    background: var(--accent-active);
  }

  .gradient {
    background: var(--accent-gradient);
    color: var(--on-accent);
    box-shadow: var(--accent-glow);
  }

  .secondary.btn {
    border-color: var(--border);
    background: var(--surface-raised);
    color: var(--text);
  }

  .ghost {
    background: transparent;
    color: var(--text);
  }

  .ghost:hover,
  .secondary.btn:hover {
    background: var(--fill-hover);
  }

  .ai {
    background: var(--ai);
    color: var(--on-ai);
  }

  .ai:hover {
    background: var(--ai-hover);
  }

  .field {
    width: 100%;
    padding: 6px 10px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--bg);
    color: var(--text);
    font: inherit;
  }

  .field::placeholder {
    color: var(--text-muted);
  }

  .badge {
    display: inline-flex;
    padding: 2px var(--space-2);
    border-radius: var(--radius-full);
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
  }

  .badge.success {
    background: var(--success-soft);
    color: var(--success-text);
  }

  .badge.warning {
    background: var(--warning-soft);
    color: var(--warning-text);
  }

  .badge.danger {
    background: var(--danger-soft);
    color: var(--danger-text);
  }

  .badge.accent {
    background: var(--accent-soft);
    color: var(--accent-text);
  }

  .badge.ai-soft {
    background: var(--ai-soft);
    color: var(--ai-text);
  }

  .surfaces {
    display: grid;
    grid-template-columns: repeat(2, 1fr);
    gap: var(--space-2);
  }

  .surfaces div {
    padding: var(--space-3);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    font-family: var(--font-mono);
    font-size: var(--text-xs);
  }

  /* Галерея палитр: каждая карточка получает свои переменные инлайн */
  .gallery {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(230px, 1fr));
    gap: var(--space-3);
  }

  .mini {
    padding: var(--space-3);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--bg);
    color: var(--text);
  }

  .mini-head {
    display: flex;
    justify-content: space-between;
    margin-bottom: var(--space-1);
  }

  .strip {
    display: flex;
    gap: 3px;
  }

  .strip span {
    flex: 1;
    height: 8px;
    border-radius: var(--radius-xs);
  }

  /* Таблицы */
  table {
    width: 100%;
    max-width: 760px;
    border-collapse: collapse;
  }

  th,
  td {
    padding: var(--space-1) var(--space-2);
    border-bottom: 1px solid var(--border);
    text-align: left;
  }

  th {
    color: var(--text-secondary);
    font-weight: var(--weight-medium);
  }

  .num {
    font-variant-numeric: tabular-nums;
  }

  .tokens {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(320px, 1fr));
    gap: var(--space-1) var(--space-4);
  }

  .token {
    display: grid;
    grid-template-columns: auto auto 1fr;
    align-items: center;
    gap: var(--space-2);
    min-width: 0;
  }

  .chip-color {
    width: 18px;
    height: 18px;
    border: 1px solid var(--border);
    border-radius: var(--radius-xs);
  }

  .value {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
