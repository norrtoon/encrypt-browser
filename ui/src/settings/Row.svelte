<script lang="ts">
  /* Одна настройка: название и пояснение, справа (или ниже, `stacked`) управление. */
  import type { Snippet } from 'svelte'

  let {
    title,
    hint,
    stacked = false,
    children,
  }: { title: string; hint?: string; stacked?: boolean; children: Snippet } = $props()
</script>

<div class="row" class:stacked>
  <div class="about">
    <h3>{title}</h3>
    {#if hint}<p>{hint}</p>{/if}
  </div>
  <div class="control">{@render children()}</div>
</div>

<style>
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3) var(--space-8);
    padding: var(--space-5) 0;
  }

  .row + :global(.row) {
    border-top: 1px solid var(--border);
  }

  .stacked {
    flex-direction: column;
    align-items: stretch;
  }

  h3 {
    margin: 0;
    font-size: var(--text-base);
    font-weight: var(--weight-semibold);
  }

  p {
    max-width: 56ch;
    margin: 2px 0 0;
    color: var(--text-secondary);
    text-wrap: pretty;
  }

  .control {
    flex: none;
    max-width: 100%;
  }

  @container settings (max-width: 480px) {
    .row:has(:global(.seg)) {
      flex-direction: column;
      align-items: stretch;
    }
  }
</style>
