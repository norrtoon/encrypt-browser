<script lang="ts">
  // Служебная вьюшка интерфейса над страницей сайта (SPEC §3).
  import Toolbar from './chrome/Toolbar.svelte'
</script>

<Toolbar />

<style>
  /* Вьюшка ровно по высоте полосы: прокрутка не нужна. */
  :global(html),
  :global(body) {
    overflow: hidden;
  }
</style>
