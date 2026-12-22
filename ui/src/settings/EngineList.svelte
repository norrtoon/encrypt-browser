<script lang="ts">
  import { engineHost } from './engineTemplate'
  import type { EngineOption } from './types'

  let {
    label,
    engines,
    selected,
    onselect,
    onedit,
  }: {
    label: string
    engines: readonly EngineOption[]
    selected: string
    onselect: (id: string) => void
    /** Есть только у своих поисковиков. */
    onedit?: (engine: EngineOption) => void
  } = $props()
</script>

<!-- Встроенные и свои — одна группа переключателей: у них общее имя. -->
<div role="radiogroup" aria-label={label} class="list">
  {#each engines as e (e.id)}
    <div class="item">
      <label>
        <input type="radio" name="engine" value={e.id} checked={selected === e.id} onchange={() => onselect(e.id)} />
        <span class="name">{e.name}</span>
        <span class="host">{engineHost(e.template)}</span>
      </label>
      {#if onedit}
        <button type="button" class="btn quiet" aria-label="Изменить {e.name}" onclick={() => onedit(e)}>Изменить</button>
      {/if}
    </div>
  {/each}
</div>

<style>
  .list {
    margin: 0 calc(var(--space-3) * -1);
  }

  .item {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  label {
    display: flex;
    flex: 1;
    align-items: center;
    gap: var(--space-3);
    min-width: 0;
    min-height: 36px;
    padding: 0 var(--space-3);
    border-radius: var(--radius);
  }

  label:hover {
    background: var(--fill-hover);
  }

  input {
    flex: none;
    margin: 0;
  }

  .name,
  .host {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .host {
    margin-left: auto;
    color: var(--text-muted);
  }
</style>
