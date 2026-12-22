<script lang="ts" generics="T extends string">
  /* Выбор из нескольких картинок с подписью: расположение вкладок, обои. */
  import type { Snippet } from 'svelte'

  let {
    label,
    options,
    value,
    onselect,
    picture,
  }: {
    label: string
    options: readonly { id: T; name: string }[]
    value: T
    onselect: (id: T) => void
    picture: Snippet<[T]>
  } = $props()

  const name = $props.id()
</script>

<div class="choices" role="radiogroup" aria-label={label}>
  {#each options as o (o.id)}
    <label>
      <input type="radio" {name} checked={value === o.id} onchange={() => onselect(o.id)} />
      <span class="picture">{@render picture(o.id)}</span>
      <span class="name">{o.name}</span>
    </label>
  {/each}
</div>

<style>
  .choices {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(112px, 1fr));
    gap: var(--space-4);
  }

  label {
    position: relative;
    display: grid;
    gap: var(--space-2);
    color: var(--text-secondary);
  }

  input {
    position: absolute;
    inset: 0;
    z-index: 1;
    width: 100%;
    height: 100%;
    margin: 0;
    opacity: 0;
  }

  .picture {
    position: relative;
    display: block;
    height: 76px;
    overflow: hidden;
    border-radius: var(--radius);
  }

  /* Граница поверх образца: у «Без обоев» он сливается с фоном страницы. */
  .picture::after {
    content: '';
    position: absolute;
    inset: 0;
    border: 1px solid var(--border-strong);
    border-radius: inherit;
  }

  label:has(:checked) .picture {
    outline: 2px solid var(--accent-text);
    outline-offset: 2px;
  }

  label:has(:checked) .name {
    color: var(--text);
    font-weight: var(--weight-medium);
  }

  label:has(:focus-visible) {
    outline: 2px solid var(--focus-ring);
    outline-offset: 6px;
    border-radius: var(--radius-sm);
  }
</style>
