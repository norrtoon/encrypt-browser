<script lang="ts">
  // Служебная вьюшка интерфейса над страницей сайта (SPEC §3).
  import Toolbar from './chrome/Toolbar.svelte'
</script>

<Toolbar />
<!-- FullscreenHint выключен: накладывается на подсказку Chrome (docs/fullscreen.md). -->

<style>
  /* Вьюшка ровно по высоте полосы: прокрутка не нужна. */
  :global(html),
  :global(body) {
    overflow: hidden;
  }
</style>
