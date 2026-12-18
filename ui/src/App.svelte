<script lang="ts">
  // Служебная вьюшка интерфейса над страницей сайта (SPEC §3): полоса вкладок и панель
  // навигации. Высота вьюшки (76) задана в ядре: UI_BAR_HEIGHT в
  // crates/engine/src/mac/browser.rs.
  import TabBar from './chrome/TabBar.svelte'
  import Toolbar from './chrome/Toolbar.svelte'
</script>

<TabBar />
<Toolbar />

<style>
  /* Вьюшка ровно по высоте полосы: прокрутка не нужна. */
  :global(html),
  :global(body) {
    overflow: hidden;
  }
</style>
