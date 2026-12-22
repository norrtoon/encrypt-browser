<script lang="ts">
  /*
   * Страница новой вкладки: поиск, частые сайты, обои по желанию.
   * Моста к ядру нет: поиск — обычный переход, настройки — localStorage,
   * своя картинка обоев — IndexedDB этой страницы. В покое ничего не работает.
   */
  import { onDestroy } from 'svelte'
  import Icon from '../chrome/Icon.svelte'
  import { getTheme, onThemeChange, type ThemeState } from '../theme/theme'
  import { engineFromQuery, type SearchEngine } from './engines'
  import SearchBox from './SearchBox.svelte'
  import { loadSettings, saveSettings, type NewTabSettings } from './settings'
  import SettingsPanel from './SettingsPanel.svelte'
  import SiteGrid from './SiteGrid.svelte'
  import { DEFAULT_SITES } from './sites'
  import Wallpaper from './Wallpaper.svelte'
  import {
    clearWallpaper,
    loadWallpaper,
    MIN_VEIL,
    prepareImage,
    saveWallpaper,
    veilAlpha,
    type ImageStats,
  } from './wallpaper'

  let { go = (url: string) => location.assign(url) }: { go?: (url: string) => void } = $props()

  let settings = $state<NewTabSettings>(loadSettings())

  // Поисковик браузера (меню «Encrypt → Поисковик») приходит в адресе страницы. Выбор на
  // странице действует только на ней; новый выбор в меню важнее: ядро меняет адрес
  // открытой страницы без перезагрузки и шлёт popstate.
  let browserEngine = $state.raw(engineFromQuery(location.search))
  let picked = $state.raw<SearchEngine | null>(null)
  const engine = $derived(picked ?? browserEngine)
  const pick = (choice: SearchEngine) => (picked = choice)

  function onpopstate() {
    browserEngine = engineFromQuery(location.search)
    picked = null
  }

  function update(patch: Partial<NewTabSettings>) {
    settings = { ...settings, ...patch }
    saveSettings(settings)
  }

  let theme = $state<ThemeState>(getTheme())
  onDestroy(onThemeChange((s) => (theme = s)))

  /* ---- Своя картинка ---- */
  let imageUrl = $state<string | null>(null)
  let imageStats = $state<ImageStats | null>(null)
  let imageError = $state('')
  const veil = $derived(imageStats ? veilAlpha(imageStats, theme.scheme) : MIN_VEIL)

  function showImage(blob: Blob, stats: ImageStats) {
    if (imageUrl) URL.revokeObjectURL(imageUrl)
    imageUrl = URL.createObjectURL(blob)
    imageStats = stats
  }

  // Картинку читаем, только если она выбрана: без обоев страница ничего не загружает.
  $effect(() => {
    if (settings.wallpaper !== 'custom' || imageUrl) return
    loadWallpaper()
      .then((stored) => {
        if (stored) showImage(stored.blob, stored.stats)
        else update({ wallpaper: 'none' })
      })
      .catch(() => update({ wallpaper: 'none' }))
  })

  onDestroy(() => {
    if (imageUrl) URL.revokeObjectURL(imageUrl)
  })

  async function pickImage(file: File) {
    imageError = ''
    try {
      const prepared = await prepareImage(file)
      await saveWallpaper(prepared)
      showImage(prepared.blob, prepared.stats)
      update({ wallpaper: 'custom' })
    } catch (e) {
      imageError = e instanceof Error && e.message ? e.message : 'Не удалось открыть картинку'
    }
  }

  async function removeImage() {
    await clearWallpaper().catch(() => {})
    if (imageUrl) URL.revokeObjectURL(imageUrl)
    imageUrl = null
    imageStats = null
    if (settings.wallpaper === 'custom') update({ wallpaper: 'none' })
  }

  const hasImage = $derived(imageUrl !== null)
  const onWallpaper = $derived(settings.wallpaper !== 'none')
</script>

<svelte:window {onpopstate} />

<Wallpaper id={settings.wallpaper} {imageUrl} {veil} />

<div class="page" class:on-wallpaper={onWallpaper}>
  <main>
    <h1 class="wordmark">Encrypt</h1>
    <SearchBox {engine} {browserEngine} onengine={pick} ongo={go} />
    {#if settings.showSites}
      <SiteGrid sites={settings.sites} onchange={(sites) => update({ sites })} />
    {/if}
  </main>

  <button
    type="button"
    class="settings-btn"
    popovertarget="newtab-settings"
    aria-label="Настройки новой вкладки"
    title="Настройки новой вкладки"
  >
    <Icon name="gear" />
  </button>
</div>

<SettingsPanel
  id="newtab-settings"
  {settings}
  {engine}
  {browserEngine}
  {hasImage}
  {imageError}
  onengine={pick}
  onwallpaper={(id) => update({ wallpaper: id })}
  onimage={pickImage}
  onremoveimage={removeImage}
  onshowsites={(show) => update({ showSites: show })}
  onresetsites={() => update({ sites: DEFAULT_SITES.map((s) => ({ ...s })), showSites: true })}
/>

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
