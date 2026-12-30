<script lang="ts">
  import type { Snippet } from 'svelte'
  import Icon from './Icon.svelte'
  import type { IconName } from './icons'

  let {
    icon,
    label,
    onclick,
    onpointerenter,
    disabled = false,
    pressed,
    tone = 'default',
    size = 28,
    tabindex,
    children,
  }: {
    icon: IconName
    /** Подпись для экранного диктора и подсказка при наведении. */
    label: string
    onpointerenter?: () => void
    onclick?: (e: MouseEvent) => void
    disabled?: boolean
    /** Для кнопок-переключателей (закладка, звук). */
    pressed?: boolean
    tone?: 'default' | 'accent' | 'ai'
    size?: number
    tabindex?: number
    children?: Snippet
  } = $props()
</script>

<button
  type="button"
  class="icon-btn {tone}"
  style:--btn-size="{size}px"
  aria-label={label}
  title={label}
  aria-pressed={pressed}
  {disabled}
  {tabindex}
  {onclick}
  {onpointerenter}
>
  <Icon name={icon} filled={pressed && icon === 'star'} />
  {@render children?.()}
</button>

<style>
  .icon-btn {
    position: relative;
    display: inline-grid;
    place-items: center;
    flex: none;
    width: var(--btn-size);
    height: var(--btn-size);
    padding: 0;
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--text-secondary);
    cursor: default;
  }

  /* Слой наведения: меняется только opacity. */
  .icon-btn::before {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: inherit;
    background: var(--fill-hover);
    opacity: 0;
    transition: opacity var(--duration-fast) var(--ease);
  }

  .icon-btn:hover:not(:disabled)::before {
    opacity: 1;
  }

  .icon-btn:active:not(:disabled)::before {
    background: var(--fill-active);
  }

  .icon-btn :global(svg) {
    position: relative;
    transition: transform var(--duration-fast) var(--ease);
  }

  .icon-btn:active:not(:disabled) :global(svg) {
    transform: scale(0.9);
  }

  .icon-btn:disabled {
    opacity: 0.38;
  }

  .icon-btn:focus-visible {
    outline: 2px solid var(--focus-ring);
    outline-offset: -1px;
  }

  .accent[aria-pressed='true'] {
    color: var(--accent-text);
  }

  .ai {
    color: var(--ai-text);
  }
</style>
