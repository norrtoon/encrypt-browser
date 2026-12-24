<script lang="ts">
  /*
   * Ход размышлений модели: свёрнут, раскрывается по желанию. Это недоверенный черновик, а не
   * ответ, поэтому он выводится простым текстом, не копируется с ответом и не читается вслух сам.
   */
  import { visibleText } from './confirm'
  import Icon from './Icon.svelte'

  let { text, active }: { text: string; active: boolean } = $props()
  const label = $derived(active ? 'Думаю…' : 'Ход размышлений')
</script>

{#if text}
  <details>
    <summary><span class="chevron"><Icon name="chevron" size={12} /></span>{label}</summary>
    <p>{visibleText(text)}</p>
  </details>
{:else if active}
  <span class="empty">{label}</span>
{/if}

<style>
  summary,
  .empty {
    color: var(--text-muted);
  }

  summary {
    display: flex;
    align-items: center;
    gap: 6px;
    width: fit-content;
    border-radius: var(--radius-xs);
    list-style: none;
  }

  summary:hover {
    color: var(--text);
  }

  .chevron {
    transform: rotate(-90deg);
    transition: transform var(--duration-fast) var(--ease);
  }

  details[open] .chevron {
    transform: none;
  }

  p {
    max-height: 320px;
    margin: var(--space-2) 0 0 5px;
    padding-left: var(--space-3);
    border-left: 2px solid var(--border);
    color: var(--text-secondary);
    font-size: var(--text-sm);
    overflow-wrap: anywhere;
    overflow-y: auto;
    white-space: pre-wrap;
  }
</style>
