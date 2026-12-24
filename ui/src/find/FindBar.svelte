<script lang="ts">
  /*
   * Поиск по странице. Стоит в полосе справа от адреса (`nav.find`), `floating` — вариант
   * окошка поверх страницы. Текст запроса и результат хранит владелец.
   */
  import IconButton from '../chrome/IconButton.svelte'
  import { FIND_HEIGHT, FIND_WIDTH, findStatus, type FindDirection, type FindResult } from './find'

  let {
    query,
    result,
    floating = false,
    onquery,
    onstep,
    onclose,
  }: {
    query: string
    result: FindResult | null
    floating?: boolean
    onquery: (query: string) => void
    onstep: (direction: FindDirection) => void
    onclose: () => void
  } = $props()

  let input: HTMLInputElement
  const status = $derived(findStatus(query, result))
  const canStep = $derived(!!result?.total && !!query)

  /** Открыли поиск или нажали Cmd+F ещё раз: прежний текст выделен, можно печатать новый. */
  export function focus() {
    input.focus()
    input.select()
  }

  $effect(focus)

  const step = (direction: FindDirection) => canStep && onstep(direction)

  function onkeydown(e: KeyboardEvent) {
    // Enter и Esc могут относиться к набору иероглифов.
    if (e.isComposing) return
    if (e.key === 'Escape') onclose()
    else if (e.key === 'Enter' && e.target === input) step(e.shiftKey ? -1 : 1)
    // По `code`: в русской раскладке на этих клавишах другие буквы.
    else if (e.metaKey && !e.ctrlKey && !e.altKey && e.code === 'KeyG') step(e.shiftKey ? -1 : 1)
    else if (e.metaKey && !e.ctrlKey && !e.altKey && !e.shiftKey && e.code === 'KeyF') focus()
    else return
    e.preventDefault()
  }
</script>

<svelte:window {onkeydown} />

<div
  class="find-bar"
  class:floating
  role="search"
  aria-label="Поиск по странице"
  style:width={floating ? `${FIND_WIDTH}px` : null}
  style:height={floating ? `${FIND_HEIGHT}px` : null}
>
  <input
    bind:this={input}
    type="text"
    value={query}
    oninput={(e) => onquery(e.currentTarget.value)}
    placeholder="Найти на странице"
    aria-label="Найти на странице"
    aria-invalid={status.missing}
    spellcheck="false"
    autocomplete="off"
    autocapitalize="off"
  />
  <span class="status" class:missing={status.missing} aria-hidden="true">{status.text}</span>
  <span class="sr-only" role="status">{status.spoken}</span>
  <IconButton icon="up" size={24} label="Предыдущее совпадение" disabled={!canStep} onclick={() => step(-1)} />
  <IconButton icon="down" size={24} label="Следующее совпадение" disabled={!canStep} onclick={() => step(1)} />
  <IconButton icon="close" size={24} label="Закрыть поиск" onclick={onclose} />
</div>

<style>
  .find-bar {
    --ring: inset 0 0 0 1px var(--border);
    position: relative;
    display: flex;
    align-items: center;
    height: 30px;
    padding: 0 3px 0 var(--space-3);
    border-radius: var(--radius);
    background: var(--surface-raised);
    box-shadow: var(--ring);
    animation: appear var(--duration) var(--ease);
  }

  .find-bar:has(input:focus) {
    --ring: inset 0 0 0 2px var(--focus-ring);
  }

  .floating {
    max-width: 100%;
    padding: 0 var(--space-2) 0 var(--space-4);
    border-radius: var(--radius-lg);
    background: var(--surface-overlay);
    box-shadow: var(--ring), var(--shadow-lg);
  }

  input {
    flex: 1;
    min-width: 44px;
    height: 100%;
    padding: 0;
    border: 0;
    outline: none;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: var(--text-base);
    text-overflow: ellipsis;
  }

  input::placeholder {
    color: var(--text-muted);
  }

  input::selection {
    background: var(--selection);
  }

  .status {
    flex: none;
    padding: 0 var(--space-1) 0 var(--space-2);
    color: var(--text-secondary);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .missing {
    color: var(--danger-text);
  }

  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }

  @keyframes appear {
    from {
      opacity: 0;
    }
  }
</style>
