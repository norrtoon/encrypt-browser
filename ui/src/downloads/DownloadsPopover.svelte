<script lang="ts" module>
  /** Размеры окошка для ядра: оно рисуется ниже полосы интерфейса, отдельной вьюшкой. */
  export const POPOVER_WIDTH = 380
  export const ROW_HEIGHT = 64
  const SHOWN = 5
  export const popoverHeight = (rows: number) => 48 + ROW_HEIGHT * Math.min(SHOWN, rows) + 8
</script>

<script lang="ts">
  /* Последние загрузки под кнопкой. Полный список на странице encrypt://downloads. */
  import DownloadRow from './DownloadRow.svelte'
  import type { Download, DownloadActions } from './types'

  let { list, actions, onall }: { list: readonly Download[]; actions: DownloadActions; onall: () => void } = $props()
</script>

<section class="popover" style:width="{POPOVER_WIDTH}px" style:height="{popoverHeight(list.length)}px" aria-label="Загрузки">
  <header>
    <h2>Загрузки</h2>
    <button type="button" onclick={onall}>Показать все</button>
  </header>
  <ul aria-label="Последние загрузки">
    {#each list.slice(0, SHOWN) as item (item.id)}
      <li style:height="{ROW_HEIGHT}px"><DownloadRow {item} {actions} /></li>
    {/each}
  </ul>
</section>

<style>
  .popover {
    max-width: 100%;
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--surface-overlay);
    box-shadow: var(--shadow-lg);
    color: var(--text);
    cursor: default;
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    height: 47px;
    padding: 0 var(--space-2) 0 var(--space-4);
  }

  h2 {
    margin: 0;
    font-size: var(--text-base);
    font-weight: var(--weight-semibold);
  }

  header button {
    min-height: 28px;
    padding: 0 var(--space-2);
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--accent-text);
    font: inherit;
  }

  header button:hover {
    background: var(--fill-hover);
  }

  header button:focus-visible {
    outline: 2px solid var(--focus-ring);
  }

  ul {
    margin: 0;
    padding: 0 var(--space-1);
    list-style: none;
  }
</style>
