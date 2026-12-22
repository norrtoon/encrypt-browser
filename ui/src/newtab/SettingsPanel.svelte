<script lang="ts">
  /*
   * Маленькие настройки страницы: поисковик, обои, частые сайты.
   * Панель — нативный popover: закрывается кликом мимо и Esc без своего кода.
   */
  import EngineBadge from './EngineBadge.svelte'
  import { engineChoices, type SearchEngine } from './engines'
  import { WALLPAPERS, type NewTabSettings, type WallpaperId } from './settings'

  let {
    id,
    settings,
    engine,
    browserEngine,
    hasImage,
    imageError,
    onengine,
    onwallpaper,
    onimage,
    onremoveimage,
    onshowsites,
    onresetsites,
  }: {
    id: string
    settings: NewTabSettings
    engine: SearchEngine
    /** Поисковик, выбранный в браузере. */
    browserEngine: SearchEngine
    hasImage: boolean
    imageError: string
    onengine: (engine: SearchEngine) => void
    onwallpaper: (id: WallpaperId) => void
    onimage: (file: File) => void
    onremoveimage: () => void
    onshowsites: (show: boolean) => void
    onresetsites: () => void
  } = $props()

  let fileInput: HTMLInputElement
</script>

<div {id} popover="auto" class="panel" aria-label="Настройки новой вкладки">
  <h2>Новая вкладка</h2>

  <fieldset>
    <legend>Поисковик на этой странице</legend>
    <div class="engines">
      {#each engineChoices(browserEngine) as e (e.id)}
        <label class="option" class:checked={engine.id === e.id}>
          <input type="radio" name="engine" value={e.id} checked={engine.id === e.id} onchange={() => onengine(e)} />
          <EngineBadge engine={e} size={16} />
          <span>{e.name}</span>
        </label>
      {/each}
    </div>
  </fieldset>

  <fieldset>
    <legend>Обои</legend>
    <div class="walls">
      {#each WALLPAPERS as w (w.id)}
        <label class="wall" title={w.name}>
          <input
            type="radio"
            name="wallpaper"
            value={w.id}
            checked={settings.wallpaper === w.id}
            onchange={() => onwallpaper(w.id)}
          />
          <span class="swatch {w.id}" aria-hidden="true"></span>
          <span class="wall-name">{w.name}</span>
        </label>
      {/each}
      <label class="wall" title="Своя картинка">
        <input
          type="radio"
          name="wallpaper"
          value="custom"
          checked={settings.wallpaper === 'custom'}
          disabled={!hasImage}
          onchange={() => onwallpaper('custom')}
        />
        <span class="swatch custom" aria-hidden="true">+</span>
        <span class="wall-name">Своя</span>
      </label>
    </div>
    <div class="row">
      <button type="button" class="link" onclick={() => fileInput.click()}>
        {hasImage ? 'Выбрать другую картинку…' : 'Выбрать картинку…'}
      </button>
      {#if hasImage}
        <button type="button" class="link danger" onclick={onremoveimage}>Убрать</button>
      {/if}
      <input
        bind:this={fileInput}
        type="file"
        accept="image/*"
        hidden
        onchange={(e) => {
          const file = e.currentTarget.files?.[0]
          if (file) onimage(file)
          e.currentTarget.value = ''
        }}
      />
    </div>
    {#if imageError}<p class="error" role="alert">{imageError}</p>{/if}
  </fieldset>

  <fieldset>
    <legend>Частые сайты</legend>
    <label class="switch">
      <input type="checkbox" checked={settings.showSites} onchange={(e) => onshowsites(e.currentTarget.checked)} />
      <span>Показывать</span>
    </label>
    <button type="button" class="link" onclick={onresetsites}>Вернуть набор по умолчанию</button>
  </fieldset>
</div>

<style>
  .panel {
    position: fixed;
    inset: auto var(--space-4) 64px auto;
    width: min(320px, calc(100vw - 32px));
    max-height: calc(100vh - 96px);
    margin: 0;
    padding: var(--space-4);
    overflow: auto;
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--surface-overlay);
    color: var(--text);
    box-shadow: var(--shadow-lg);
    transform-origin: bottom right;
  }

  .panel:popover-open {
    animation: pop-in var(--duration-fast) var(--ease);
  }

  h2 {
    margin: 0 0 var(--space-3);
    font-size: var(--text-md);
    font-weight: var(--weight-semibold);
  }

  fieldset {
    margin: 0 0 var(--space-4);
    padding: 0;
    border: 0;
  }

  fieldset:last-child {
    margin-bottom: 0;
  }

  legend {
    margin-bottom: var(--space-2);
    padding: 0;
    color: var(--text-secondary);
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
  }

  .engines {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 2px;
  }

  .option {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    height: 30px;
    padding: 0 var(--space-2);
    border-radius: var(--radius-sm);
    font-size: var(--text-sm);
  }

  .option:hover {
    background: var(--fill-hover);
  }

  .option.checked {
    background: var(--accent-soft);
    color: var(--accent-text);
  }

  /* Радиокнопки скрыты визуально, но доступны с клавиатуры. */
  .option input,
  .wall input {
    position: absolute;
    opacity: 0;
    pointer-events: none;
  }

  .option:has(input:focus-visible),
  .wall:has(input:focus-visible) .swatch,
  .switch input:focus-visible,
  .link:focus-visible {
    outline: 2px solid var(--focus-ring);
    outline-offset: 1px;
  }

  .walls {
    display: grid;
    grid-template-columns: repeat(5, 1fr);
    gap: var(--space-2);
  }

  .wall {
    position: relative;
    display: grid;
    justify-items: center;
    gap: var(--space-1);
    font-size: var(--text-xs);
    color: var(--text-secondary);
  }

  .wall:has(input:disabled) {
    opacity: 0.45;
  }

  .swatch {
    display: grid;
    place-items: center;
    width: 100%;
    aspect-ratio: 1;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg);
    color: var(--text-muted);
  }

  .wall:has(input:checked) .swatch {
    box-shadow:
      0 0 0 2px var(--surface-overlay),
      0 0 0 4px var(--accent-text);
  }

  /* Миниатюры повторяют градиенты Wallpaper.svelte. */
  .swatch.aurora {
    background:
      radial-gradient(70% 60% at 15% 10%, color-mix(in srgb, var(--accent) 45%, transparent), transparent 70%),
      radial-gradient(60% 50% at 90% 20%, color-mix(in srgb, var(--ai) 35%, transparent), transparent 70%),
      radial-gradient(80% 60% at 50% 110%, color-mix(in srgb, var(--accent-2) 40%, transparent), transparent 70%),
      var(--bg);
  }

  .swatch.dusk {
    background: linear-gradient(165deg, color-mix(in srgb, var(--accent-2) 40%, var(--bg)), var(--bg) 80%);
  }

  .swatch.mist {
    background:
      radial-gradient(90% 70% at 50% 0%, color-mix(in srgb, var(--accent) 35%, transparent), transparent 75%),
      var(--bg);
  }

  .wall-name {
    max-width: 100%;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .row {
    display: flex;
    gap: var(--space-3);
    margin-top: var(--space-2);
  }

  .link {
    padding: 0;
    border: 0;
    background: none;
    color: var(--accent-text);
    font: inherit;
    font-size: var(--text-sm);
  }

  .link:hover {
    text-decoration: underline;
  }

  .danger {
    color: var(--danger-text);
  }

  .error {
    margin: var(--space-2) 0 0;
    color: var(--danger-text);
    font-size: var(--text-sm);
  }

  .switch {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    margin-bottom: var(--space-2);
    font-size: var(--text-sm);
  }

  .switch input {
    accent-color: var(--accent);
  }

  @keyframes pop-in {
    from {
      opacity: 0;
      transform: scale(0.96) translateY(4px);
    }
  }
</style>
