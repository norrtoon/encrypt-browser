<script lang="ts">
  /*
   * Страница новой вкладки: поиск, частые сайты, обои по желанию.
   * Моста к ядру нет: поиск — обычный переход, набор сайтов — localStorage, остальное
   * ядро передаёт в адресе. Своя картинка обоев — IndexedDB этой страницы.
   * В покое ничего не работает.
   */
  import { onDestroy } from 'svelte'
  import Icon from '../chrome/Icon.svelte'
  import { themeFromQuery } from '../theme/query'
  import { getTheme, initTheme, onThemeChange, type ThemeState } from '../theme/theme'
  import { engineFromQuery, type SearchEngine } from './engines'
  import SearchBox from './SearchBox.svelte'
  import { DEFAULT_VIEW, loadSettings, saveSites, viewFromQuery, withView, type NewTabView } from './settings'
  import SiteGrid from './SiteGrid.svelte'
  import type { Site } from './sites'
  import Wallpaper from './Wallpaper.svelte'
  import { loadWallpaper, MIN_VEIL, veilAlpha, type ImageStats } from './wallpaper'

  let { go = (url: string) => location.assign(url) }: { go?: (url: string) => void } = $props()

  const stored = loadSettings()
  let sites = $state.raw<Site[]>(stored.sites)

  // Настройки браузера приходят в адресе страницы. Когда их меняют, ядро меняет адрес
  // открытой страницы без перезагрузки и шлёт popstate.
  let view = $state.raw<NewTabView>(viewFromQuery(location.search) ?? stored.view ?? DEFAULT_VIEW)
  let browserEngine = $state.raw(engineFromQuery(location.search))
  // Выбор поисковика на странице действует только на ней; новый выбор в браузере важнее.
  let picked = $state.raw<SearchEngine | null>(null)
  const engine = $derived(picked ?? browserEngine)
  const pick = (choice: SearchEngine) => (picked = choice)

  // До 1.5 вид хранила страница: ядро его ещё не знает, сообщаем адресом (docs/settings.md).
  if (!viewFromQuery(location.search) && stored.view) {
    history.replaceState(null, '', withView(location.search, stored.view))
  }

  function onpopstate() {
    initTheme(themeFromQuery(location.search))
    view = viewFromQuery(location.search) ?? view
    const next = engineFromQuery(location.search)
    if (next.id !== browserEngine.id || next.template !== browserEngine.template) picked = null
    browserEngine = next
  }

  function changeSites(next: Site[]) {
    sites = next
    saveSites(next)
  }

  let theme = $state<ThemeState>(getTheme())
  onDestroy(onThemeChange((s) => (theme = s)))

  /* ---- Своя картинка ---- */
  let imageUrl = $state<string | null>(null)
  let imageStats = $state<ImageStats | null>(null)
  const veil = $derived(imageStats ? veilAlpha(imageStats, theme.scheme) : MIN_VEIL)

  // Картинку читаем, только если она выбрана: без обоев страница ничего не загружает.
  $effect(() => {
    if (view.wallpaper !== 'custom' || imageUrl) return
    loadWallpaper()
      .then((stored) => {
        if (!stored) return
        imageUrl = URL.createObjectURL(stored.blob)
        imageStats = stored.stats
      })
      .catch(() => {})
  })

  onDestroy(() => {
    if (imageUrl) URL.revokeObjectURL(imageUrl)
  })

  const onWallpaper = $derived(view.wallpaper !== 'none')
</script>

<svelte:window {onpopstate} />

<Wallpaper id={view.wallpaper} {imageUrl} {veil} />

<div class="page" class:on-wallpaper={onWallpaper}>
  <main>
    <h1 class="wordmark">Encrypt</h1>
    <SearchBox {engine} {browserEngine} onengine={pick} ongo={go} />
    {#if view.showSites}
      <SiteGrid {sites} onchange={changeSites} />
    {/if}
  </main>

  <button
    type="button"
    class="settings-btn"
    onclick={() => go('encrypt://settings/?section=newtab')}
    aria-label="Настройки новой вкладки"
    title="Настройки новой вкладки"
  >
    <Icon name="gear" />
  </button>
</div>

<style>
  .page {
    position: relative;
    z-index: 1;
    display: grid;
    min-height: 100vh;
    padding: var(--space-6) var(--space-4);
  }

  main {
    display: grid;
    /* Название, поиск и плитки вместе по центру экрана. */
    align-content: center;
    justify-items: center;
    gap: var(--space-8);
    width: 100%;
    max-width: 600px;
    margin: 0 auto;
    /* Небольшой сдвиг вверх: оптический центр выше геометрического. */
    padding-bottom: 6vh;
  }

  .wordmark {
    margin: 0 0 calc(var(--space-2) * -1);
    font-family: var(--font-display);
    font-size: 34px;
    font-weight: 300;
    letter-spacing: -0.01em;
    line-height: 1;
    color: var(--text);
    user-select: none;
  }

  .settings-btn {
    position: fixed;
    right: var(--space-4);
    bottom: var(--space-4);
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    padding: 0;
    border: 1px solid transparent;
    border-radius: var(--radius-full);
    background: transparent;
    color: var(--text-secondary);
  }

  .settings-btn::before {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: inherit;
    background: var(--fill-hover);
    opacity: 0;
    transition: opacity var(--duration-fast) var(--ease);
  }

  .settings-btn:hover::before {
    opacity: 1;
  }

  .settings-btn :global(svg) {
    position: relative;
    transition: transform var(--duration) var(--ease);
  }

  .settings-btn:hover :global(svg) {
    transform: rotate(30deg);
  }

  .settings-btn:focus-visible {
    outline: 2px solid var(--focus-ring);
    outline-offset: 2px;
  }

  /* На обоях кнопка получает подложку, чтобы не теряться. */
  .on-wallpaper .settings-btn {
    border-color: var(--border);
    background: var(--surface);
  }

  @media (max-height: 560px) {
    main {
      padding-bottom: 0;
    }
  }
</style>
