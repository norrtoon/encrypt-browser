<script lang="ts">
  // Служебная вьюшка интерфейса над страницей сайта (SPEC §3): полоса вкладок (40) и панель
  // навигации (40) с линией снизу (1). Высота вьюшки (81) задана в ядре: UI_BAR_HEIGHT в
  // crates/engine/src/mac/browser.rs.
  import BrowserChrome from './chrome/BrowserChrome.svelte'
  import { onEvent } from './chrome/ipc'
  import { actions, browser } from './chrome/tabs.svelte'
  import { setTheme } from './theme/theme'

  let chrome: ReturnType<typeof BrowserChrome> | undefined = $state()

  // Ядро просит фокус в адресной строке (Cmd+T, Cmd+L), не приняло введённый адрес или
  // сообщает новую тему из настроек.
  $effect(() =>
    onEvent((event) => {
      if (event.type === 'FocusAddressBar') chrome?.focusAddress(event.select)
      else if (event.type === 'AddressUnsupported') chrome?.rejectAddress()
      else if (event.type === 'TabDropped') chrome?.placeTab(String(event.id), event.x)
      else if (event.type === 'ThemeChanged') setTheme(event.theme)
    }),
  )
</script>

<BrowserChrome
  bind:this={chrome}
  tabs={browser.tabs}
  groups={[]}
  activeId={browser.activeId}
  layout="horizontal"
  sidebarCollapsed={false}
  fullscreen={browser.fullscreen}
  {actions}
/>

<style>
  /* Вьюшка ровно по высоте полосы: прокрутка не нужна. */
  :global(html),
  :global(body) {
    overflow: hidden;
  }
</style>
