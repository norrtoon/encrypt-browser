<script lang="ts">
  /* Очистка истории за промежуток. Сколько записей пропадёт, видно до нажатия. */
  import Dialog from '../settings/Dialog.svelte'
  import { count } from '../text'
  import { RANGES, rangeOf, type RangeId } from './ranges'
  import type { TimeRange } from './types'

  let {
    now,
    oncount,
    onclear,
    onclose,
  }: {
    now: number
    oncount: (range: TimeRange) => Promise<number>
    onclear: (range: TimeRange) => void
    onclose: () => void
  } = $props()

  let picked = $state<RangeId>('hour')
  let dates = $state({ from: '', to: '' })
  const range = $derived(rangeOf(picked, now, dates))
  let amount = $state<number | null>(null)

  $effect(() => {
    let stale = false
    amount = null
    if (range) void oncount(range).then((n) => !stale && (amount = n))
    return () => (stale = true)
  })
  const ready = $derived(range !== null && amount !== 0)
</script>

<Dialog title="Очистить историю" {onclose}>
  <fieldset>
    <legend class="sr-only">За какое время</legend>
    {#each RANGES as r (r.id)}
      <label><input type="radio" name="range" value={r.id} bind:group={picked} />{r.name}</label>
    {/each}
  </fieldset>
  {#if picked === 'dates'}
    <div class="dates">
      <label>С <input type="date" bind:value={dates.from} max={dates.to || undefined} /></label>
      <label>по <input type="date" bind:value={dates.to} min={dates.from || undefined} /></label>
    </div>
  {/if}
  <p class="note">
    <span role="status"
      >{#if !range}Выберите первый и последний день.{:else if amount === 0}За это время записей нет.{:else if amount !== null}Будет удалено:
        {count(amount, 'запись', 'записи', 'записей')}. Вернуть их нельзя.{/if}</span
    >
    Закладки, пароли и открытые вкладки останутся.
  </p>
  <div class="actions">
    <button type="button" class="btn" onclick={onclose}>Отмена</button>
    <button
      type="button"
      class="btn danger"
      aria-disabled={!ready}
      onclick={() => {
        if (!ready || !range) return
        onclear(range)
        onclose()
      }}>Очистить</button
    >
  </div>
</Dialog>

<style>
  fieldset {
    display: grid;
    margin: 0 calc(var(--space-2) * -1);
    padding: 0;
    border: 0;
  }

  fieldset label {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    min-height: 32px;
    padding: 0 var(--space-2);
    border-radius: var(--radius-sm);
  }

  fieldset label:hover {
    background: var(--fill-hover);
  }

  fieldset input {
    margin: 0;
  }

  .dates {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2) var(--space-3);
    padding: var(--space-2) 0 0 22px;
  }

  .dates input {
    height: 32px;
    margin-left: var(--space-1);
    padding: 0 var(--space-2);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius);
    background: var(--bg);
    color: var(--text);
    font: inherit;
  }

  .note {
    min-height: 58px;
    margin: var(--space-4) 0 0;
    color: var(--text-secondary);
    text-wrap: pretty;
  }

  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
</style>
