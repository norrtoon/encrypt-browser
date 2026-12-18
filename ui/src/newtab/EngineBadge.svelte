<script lang="ts">
  /* Значок поисковика: буква на плашке его цвета (без загрузки логотипа). */
  import type { SearchEngine } from './engines'
  import { inkOn } from './sites'

  let { engine, size = 20 }: { engine: SearchEngine; size?: number } = $props()
</script>

<span
  class="badge"
  aria-hidden="true"
  style:--badge={engine.color}
  style:--badge-ink={inkOn(engine.color)}
  style:--size="{size}px">{engine.letter}</span
>

<style>
  .badge {
    display: inline-grid;
    place-items: center;
    flex: none;
    width: var(--size);
    height: var(--size);
    border-radius: calc(var(--size) * 0.3);
    background: var(--badge);
    color: var(--badge-ink);
    font-size: calc(var(--size) * 0.55);
    font-weight: var(--weight-semibold);
    line-height: 1;
  }
</style>
