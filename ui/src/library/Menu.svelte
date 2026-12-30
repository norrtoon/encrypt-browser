<script lang="ts" module>
  export interface MenuItem {
    label: string
    run: () => void
    danger?: boolean
    /** Черта перед пунктом. */
    divider?: boolean
  }
</script>

<script lang="ts">
  /*
   * Одно меню на страницу. Клик мимо и Esc закрывает сам браузер (popover="auto"),
   * там же возвращается фокус.
   */
  import { tick } from 'svelte'

  // На панели меню занимает собственное окно CEF, в библиотеке — HTML popover.
  let { inline, name }: { inline?: MenuItem[]; name?: string } = $props()
  $effect(() => {
    if (inline) void tick().then(() => buttons()[0]?.focus())
  })

  let items = $state.raw<MenuItem[]>([])
  let label = $state('')
  let node: HTMLElement
  let opener: HTMLElement | null = null

  const buttons = () => [...node.querySelectorAll<HTMLElement>('button')]

  /** Открывает меню у кнопки или в точке. */
  export async function open(name: string, list: MenuItem[], at: HTMLElement | { x: number; y: number }) {
    opener = document.activeElement as HTMLElement | null
    items = list
    label = name
    await tick()
    node.showPopover()
    const box = at instanceof HTMLElement ? at.getBoundingClientRect() : { left: at.x, right: at.x, top: at.y, bottom: at.y }
    const { offsetWidth: w, offsetHeight: h } = node
    const left = at instanceof HTMLElement ? box.right - w : box.left
    const top = box.bottom + h + 8 > innerHeight ? box.top - h - 4 : box.bottom + 4
    node.style.left = `${Math.max(8, Math.min(left, innerWidth - w - 8))}px`
    node.style.top = `${Math.max(8, top)}px`
    buttons()[0]?.focus()
  }

  function onkeydown(e: KeyboardEvent) {
    const all = buttons()
    const i = all.indexOf(node.ownerDocument.activeElement as HTMLElement)
    const next = { ArrowDown: i + 1, ArrowUp: i - 1, Home: 0, End: all.length - 1 }[e.key]
    if (e.key === 'Tab' && !inline) node.hidePopover()
    if (next === undefined) return
    e.preventDefault()
    e.stopPropagation()
    all[(next + all.length) % all.length]?.focus()
  }

  function run(item: MenuItem) {
    if (inline) return item.run()
    node.hidePopover()
    // Фокус на строку вернётся раньше действия: диалог запомнит её как место возврата.
    opener?.focus()
    item.run()
  }
</script>

<div class="menu" class:inline={!!inline} popover={inline ? undefined : "auto"} role="menu" tabindex="-1" aria-label={name ?? label} bind:this={node} {onkeydown}>
  {#each inline ?? items as item (item.label)}
    {#if item.divider}<hr />{/if}
    <button type="button" role="menuitem" tabindex="-1" class:danger={item.danger} onclick={() => run(item)}>{item.label}</button>
  {/each}
</div>

<style>
  .menu {
    position: fixed;
    inset: auto;
    min-width: 200px;
    max-width: min(320px, calc(100vw - 16px));
    margin: 0;
    padding: var(--space-1);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface-overlay);
    box-shadow: var(--shadow-lg);
    color: var(--text);
  }

  .menu.inline {
    position: static;
    display: grid;
    width: 100%;
    max-width: none;
    min-height: 100vh;
  }

  .menu:popover-open {
    display: grid;
    animation: appear var(--duration-fast) var(--ease);
  }

  hr {
    width: 100%;
    margin: var(--space-1) 0;
    border: 0;
    border-top: 1px solid var(--border);
  }

  button {
    min-height: 30px;
    padding: 0 var(--space-2);
    overflow: hidden;
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--text);
    font: inherit;
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  button:is(:hover, :focus-visible) {
    background: var(--fill-hover);
  }

  button:focus-visible {
    outline: 2px solid var(--focus-ring);
    outline-offset: -2px;
  }

  .danger {
    color: var(--danger-text);
  }

  @keyframes appear {
    from {
      opacity: 0;
      transform: translateY(-4px);
    }
  }
</style>
