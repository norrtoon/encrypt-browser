<script lang="ts">
  /* Значок блокировщика рекламы со счётчиком заблокированных запросов. */
  import IconButton from './IconButton.svelte'

  let { count, onclick }: { count: number; onclick: () => void } = $props()
  const shown = $derived(count > 99 ? '99+' : String(count))
</script>

<span class="blocker" class:active={count > 0}>
  <IconButton
    icon="shield"
    size={24}
    label={count > 0 ? `Блокировщик: заблокировано ${count}` : 'Блокировщик: ничего не заблокировано'}
    {onclick}
  />
  {#if count > 0}
    <span class="count" aria-hidden="true">{shown}</span>
  {/if}
</span>

<style>
  .blocker {
    position: relative;
    display: inline-flex;
  }

  .active :global(.icon-btn) {
    color: var(--accent-text);
  }

  .count {
    position: absolute;
    right: -3px;
    bottom: 0;
    min-width: 14px;
    height: 14px;
    padding: 0 3px;
    border-radius: var(--radius-full);
    background: var(--accent);
    color: var(--on-accent);
    font-size: 9px;
    font-weight: var(--weight-semibold);
    line-height: 14px;
    text-align: center;
    pointer-events: none;
    font-variant-numeric: tabular-nums;
  }

  @container chrome (max-width: 520px) {
    .count {
      display: none;
    }
  }
</style>
