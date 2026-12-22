<script lang="ts">
  /* Шаги ИИ. Пока идут, список раскрыт; после успеха сворачивается в строку. */
  import Icon from './Icon.svelte'
  import type { IconName } from './icons'
  import type { Step, StepState } from './types'

  let { steps }: { steps: Step[] } = $props()

  const LABELS: Record<StepState, string> = {
    running: 'выполняется',
    done: 'готово',
    error: 'ошибка',
    cancelled: 'отменено',
  }
  const MARKS: Record<Exclude<StepState, 'running'>, IconName> = { done: 'check', error: 'close', cancelled: 'minus' }

  const state = $derived<StepState>(
    steps.some((s) => s.state === 'running')
      ? 'running'
      : steps.some((s) => s.state === 'cancelled')
        ? 'cancelled'
        : (steps.at(-1)?.state ?? 'done'),
  )
  const summary = $derived(
    state === 'running'
      ? 'Выполняю'
      : state === 'cancelled'
        ? 'Остановлено'
        : state === 'error'
          ? 'Не получилось'
          : 'Готово',
  )
</script>

<details open={state !== 'done'}>
  <summary>
    <span>{summary}</span>
    <span class="count">шагов: {steps.length}</span>
    <span class="chevron"><Icon name="chevron" size={12} /></span>
  </summary>
  <ol>
    {#each steps as s (s.id)}
      <li class={s.state}>
        <span class="mark">
          {#if s.state === 'running'}<span class="spinner"></span>{:else}<Icon name={MARKS[s.state]} size={12} />{/if}
        </span>
        <span class="text">
          {s.label}<span class="sr-only">, {LABELS[s.state]}</span>
          {#if s.detail}<span class="detail">{s.detail}</span>{/if}
        </span>
      </li>
    {/each}
  </ol>
</details>

<style>
  details {
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }

  summary {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: 7px var(--space-3);
    border-radius: var(--radius);
    font-weight: var(--weight-medium);
    list-style: none;
  }

  summary:hover {
    background: var(--fill-hover);
  }

  .count {
    flex: 1;
    color: var(--text-muted);
    font-weight: var(--weight-regular);
  }

  .chevron {
    color: var(--text-muted);
    transition: transform var(--duration-fast) var(--ease);
  }

  details[open] .chevron {
    transform: rotate(180deg);
  }

  ol {
    display: grid;
    gap: var(--space-2);
    margin: 0;
    padding: var(--space-1) var(--space-3) var(--space-3);
    list-style: none;
  }

  li {
    display: flex;
    gap: var(--space-2);
  }

  .mark {
    display: grid;
    flex: none;
    place-items: center;
    width: 16px;
    height: 19px;
    color: var(--text-muted);
  }

  .done .mark {
    color: var(--success-text);
  }

  .error .mark {
    color: var(--danger-text);
  }

  .cancelled {
    color: var(--text-muted);
  }

  .text {
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .detail {
    display: block;
    color: var(--text-muted);
    font-size: var(--text-sm);
  }

  .error .detail {
    color: var(--danger-text);
  }

  .spinner {
    width: 12px;
    height: 12px;
    border: 1.5px solid var(--ai-border);
    border-top-color: var(--ai-text);
    border-radius: var(--radius-full);
    animation: spin 800ms linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(1turn);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .spinner {
      animation: none;
    }
  }

  :global(:root.power-saving) .spinner {
    animation: none;
  }
</style>
