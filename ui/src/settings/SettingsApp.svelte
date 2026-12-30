<script lang="ts">
  /* Экран настроек, подключённый к ядру: значения приходят событиями, изменения уходят командами. */
  import type { SitePermissions } from '../permissions/types'
  import { ENGINES } from '../newtab/engines'
  import { setTheme } from '../theme/theme'
  import { createBridge, type SettingsEvent } from './bridge'
  import type { SectionId } from './sections'
  import SettingsPage from './SettingsPage.svelte'
  import { DEFAULTS, type SettingsActions, type SettingsValues } from './types'

  let { section }: { section?: SectionId } = $props()

  /** null — ядро ещё не прислало значения. */
  let values = $state.raw<SettingsValues | null>(null)
  let sites = $state.raw<SitePermissions[]>([])
  let page = $state<ReturnType<typeof SettingsPage>>()

  const bridge = createBridge((command) => window.encryptSettings?.send(JSON.stringify(command)))

  window.__encryptSettings = (event: SettingsEvent) => {
    bridge.receive(event)
    if (event.type === 'Values') {
      const { mode, palette, customAccent, siteTint } = event.values
      setTheme({ mode, palette, customAccent, siteTint })
      values = { ...DEFAULTS, ...event.values }
    } else if (event.type === 'Sites') {
      sites = Object.entries(event.sites).map(([host, values]) => ({ host, values }))
    } else if (event.type === 'OpenSection') {
      page?.open(event.section)
    }
  }

  const actions: SettingsActions = {
    ...bridge.actions,
    onpreview: (patch) => {
      setTheme(patch)
      bridge.actions.onpreview(patch)
    },
    // Своя картинка обоев появится вместе с флагом customWallpaper.
    onpickwallpaper: () => {},
  }
</script>

{#if values}
  <SettingsPage
    bind:this={page}
    {values}
    {sites}
    engines={ENGINES}
    features={{ verticalTabs: false, transparency: false, customWallpaper: false, sitePermissions: true }}
    {section}
    {actions}
  />
{/if}
