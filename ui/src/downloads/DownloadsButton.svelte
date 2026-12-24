<script lang="ts">
  /*
   * Кнопка загрузок в панели. Показывать её, только когда загрузки есть, — дело владельца.
   * Ход виден кольцом; без движения: кольцо меняется вместе с данными.
   */
  import Icon from '../chrome/Icon.svelte'
  import { summarize } from './progress'
  import type { Download } from './types'

  let {
    list,
    unseen = false,
    expanded = false,
    onclick,
  }: {
    list: readonly Download[]
    /** Что-то скачалось, а список ещё не открывали. */
    unseen?: boolean
    expanded?: boolean
    onclick: () => void
  } = $props()

  const summary = $derived(summarize(list))
  const LENGTH = 2 * Math.PI * 12
</script>

<button
  type="button"
  class="button"
  aria-label={summary.label}
  title={summary.label}
  aria-haspopup="dialog"
  aria-expanded={expanded}
  {onclick}
>
  {#if summary.running > 0 || summary.fraction !== null}
    <svg width="28" height="28" viewBox="0 0 28 28" aria-hidden="true">
      <circle cx="14" cy="14" r="12" />
      {#if summary.fraction !== null}
        <circle class="done" cx="14" cy="14" r="12" stroke-dasharray="{summary.fraction * LENGTH} {LENGTH}" />
      {/if}
    </svg>
  {/if}
  <Icon name="download" size={14} />
  {#if summary.attention}<span class="dot attention"></span>{:else if unseen}<span class="dot"></span>{/if}
</button>

<style>
  .button {
    position: relative;
    display: grid;
    flex: none;
    place-items: center;
    width: 28px;
    height: 28px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-full);
    background: transparent;
    color: var(--text-secondary);
  }

  .button:is(:hover, [aria-expanded='true']) {
    background: var(--fill-hover);
    color: var(--text);
  }

  .button:focus-visible {
    outline: 2px solid var(--focus-ring);
    outline-offset: -1px;
  }

  svg {
    position: absolute;
    inset: 0;
    transform: rotate(-90deg);
  }

  circle {
    fill: none;
    stroke: var(--border-strong);
    stroke-width: 2;
  }

  .done {
    stroke: var(--accent-text);
    stroke-linecap: round;
  }

  .dot {
    position: absolute;
    top: 3px;
    right: 3px;
    width: 7px;
    height: 7px;
    border-radius: var(--radius-full);
    background: var(--accent);
  }

  .attention {
    background: var(--danger);
  }
</style>
