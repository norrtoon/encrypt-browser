<script lang="ts">
  /*
   * Превью настроек, только для разработки: /#settings.
   * Параметры: #settings?section=appearance&mode=light&palette=rose&window=600&ready=0&q=тема
   * ready=0 — как в браузере сейчас: без вертикальных вкладок, прозрачности и своей картинки.
   */
  import { onDestroy } from 'svelte'
  import { ENGINES } from '../../newtab/engines'
  import { PALETTES } from '../../theme/palette'
  import { setTheme } from '../../theme/theme'
  import type { SitePermissions } from '../../permissions/types'
  import type { SectionId } from '../sections'
  import SettingsPage from '../SettingsPage.svelte'
  import { DEFAULTS, type SettingsActions, type SettingsValues } from '../types'

  const params = new URLSearchParams(location.hash.split('?')[1] ?? '')
  const mode = params.get('mode')
  const palette = PALETTES.find((p) => p.id === params.get('palette'))

  let values = $state<SettingsValues>({
    ...DEFAULTS,
    mode: mode === 'light' || mode === 'system' ? mode : 'dark',
    palette: palette?.id ?? DEFAULTS.palette,
    customEngines: [{ id: 'own1', name: 'Кулинарная книга', template: 'https://recipes.example/find?text=%s' }],
  })
  let ready = $state(params.get('ready') !== '0')
  let windowWidth = $state(Number(params.get('window')) || 0)
  let refuse = $state(false)
  let wallpaperUrl = $state<string | null>(null)
  let nextId = 2

  let sites = $state<SitePermissions[]>(
    params.get('sites') === '0'
      ? []
      : [
          { host: 'meet.example.com', values: { camera: 'allow', microphone: 'allow', notifications: 'deny' } },
          { host: 'maps.example.org', values: { location: 'allow' } },
          { host: 'ochen-dlinnyy-poddomen.novosti-i-podkasty.media.example.net', values: { notifications: 'deny' } },
        ],
  )

  const theme = (v: SettingsValues) =>
    setTheme({
      mode: v.mode,
      palette: v.palette,
      customAccent: v.customAccent,
      siteTint: v.siteTint,
      transparency: v.transparency,
    })
  theme(values)

  function forgetImage() {
    if (wallpaperUrl) URL.revokeObjectURL(wallpaperUrl)
  }
  onDestroy(forgetImage)

  const actions: SettingsActions = {
    onchange: (patch) => {
      Object.assign(values, patch)
      theme(values)
    },
    onpreview: (patch) => setTheme(patch),
    onsaveengine: async (draft) => {
      if (refuse) return 'Ядро отклонило этот адрес'
      const old = values.customEngines.find((e) => e.id === draft.id)
      if (old) Object.assign(old, { name: draft.name, template: draft.template })
      else values.customEngines.push({ id: `own${nextId++}`, name: draft.name, template: draft.template })
      return null
    },
    ondeleteengine: (id) => {
      values.customEngines = values.customEngines.filter((e) => e.id !== id)
      if (values.engine === id) values.engine = DEFAULTS.engine
    },
    onpickwallpaper: (file) => {
      forgetImage()
      wallpaperUrl = URL.createObjectURL(file)
      values.wallpaper = 'custom'
    },
    onpermission: (host, kind, value) => {
      const site = sites.find((s) => s.host === host)
      if (site) site.values[kind] = value
    },
    onforgetsite: (host) => (sites = sites.filter((s) => s.host !== host)),
    onreset: () => actions.onchange({ ...DEFAULTS }),
  }
</script>

<div class="preview">
  <div class="controls">
    <strong>Настройки</strong>
    <label><input type="checkbox" bind:checked={ready} /> Всё уже работает</label>
    <label><input type="checkbox" bind:checked={refuse} /> Ядро отклоняет поисковик</label>
    <label>
      Окно
      <select bind:value={windowWidth}>
        <option value={0}>вся ширина</option>
        <option value={600}>600</option>
        <option value={400}>400</option>
      </select>
    </label>
  </div>
  <div class="window" style:width={windowWidth ? `${windowWidth}px` : '100%'}>
    <SettingsPage
      {values}
      engines={ENGINES}
      features={{ verticalTabs: ready, transparency: ready, customWallpaper: ready, sitePermissions: ready }}
      {wallpaperUrl}
      {sites}
      section={(params.get('section') as SectionId | null) ?? undefined}
      {actions}
    />
  </div>
</div>

<style>
  .preview {
    display: flex;
    flex-direction: column;
    height: 100%;
  }

  .controls {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    gap: var(--space-2) var(--space-4);
    padding: var(--space-2) var(--space-4);
    border-bottom: 1px solid var(--border);
    background: var(--surface);
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  .controls strong {
    color: var(--text);
  }

  .controls select {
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
</style>
