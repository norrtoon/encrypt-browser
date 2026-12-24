<script lang="ts">
  /* Почему ответа нет и что с этим сделать. Слова сервера недоверенные: свёрнуты и подписаны. */
  import { visibleText } from './confirm'
  import { describeError, type ErrorAction } from './errors'
  import Icon from './Icon.svelte'
  import type { ChatError, ModelInfo } from './types'

  let { error, model, onaction }: { error: ChatError; model: ModelInfo; onaction: (action: ErrorAction) => void } =
    $props()

  const view = $derived(describeError(error, model))
</script>

<div class="notice" class:calm={view.calm} role="alert">
  <span class="mark"><Icon name={view.icon} /></span>
  <div class="body">
    <p class="title">{view.title}</p>
    <p>{view.text}</p>
    {#if error.detail}
      <details>
        <summary>Что ответил сервер</summary>
        <p class="detail">{visibleText(error.detail)}</p>
      </details>
    {/if}
    <div class="buttons">
      {#each view.actions as a, i (a.id)}
        <button type="button" class="btn" class:quiet={i > 0} onclick={() => onaction(a.id)}>{a.label}</button>
      {/each}
    </div>
  </div>
</div>

<style>
  .notice {
    display: flex;
    gap: var(--space-3);
    padding: var(--space-3);
    border: 1px solid var(--danger-border);
    border-radius: var(--radius);
    background: var(--danger-soft);
  }

  .calm {
    border-color: var(--border-strong);
    background: var(--fill-hover);
  }

  .mark {
    padding-top: 1px;
    color: var(--danger-text);
  }

  .calm .mark {
    color: var(--text-secondary);
  }

  .body {
    min-width: 0;
  }

  p {
    margin: 0;
    color: var(--text-secondary);
    overflow-wrap: anywhere;
  }

  .title {
    color: var(--text);
    font-weight: var(--weight-semibold);
  }

  details {
    margin-top: var(--space-2);
    font-size: var(--text-sm);
  }

  summary {
    width: fit-content;
    border-radius: var(--radius-xs);
    color: var(--text-secondary);
  }

  .detail {
    margin-top: var(--space-1);
    font-family: var(--font-mono);
    white-space: pre-wrap;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    margin-top: var(--space-3);
  }
</style>
