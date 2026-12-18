<script lang="ts">
  // Полоса навигации: назад / вперёд / обновить, адресная строка, индикатор загрузки.
  // Минимальный вид: финальный дизайн делает дизайн-чат (макет в ./mockup).
  import { onEvent } from './ipc'
  import { command, navigation } from './navigation.svelte'

  // Контуры 16×16, обводка 1.5 — как иконки макета (mockup/icons.ts).
  const ICON = {
    back: 'M10 3.5 5.5 8l4.5 4.5',
    forward: 'M6 3.5 10.5 8 6 12.5',
    reload: 'M12.5 8a4.5 4.5 0 1 1-1.32-3.18M12.5 3v2.5H10',
  } as const

  let input: HTMLInputElement | undefined = $state()
  let editing = $state(false)
  let draft = $state('')

  // Ядро просит фокус в адресной строке (новая вкладка, Cmd+T).
  $effect(() =>
    onEvent((event) => {
      if (event.type === 'FocusAddressBar') input?.focus()
    }),
  )

  // Пока пользователь не редактирует, строка показывает адрес страницы.
  const shown = $derived(editing ? draft : navigation.url)

  function onFocus() {
    editing = true
    draft = navigation.url
    // После того как значение подставилось, выделяем всё, как в обычных браузерах.
    queueMicrotask(() => input?.select())
  }

  function onBlur() {
    editing = false
  }

  function onKeydown(event: KeyboardEvent) {
    if (event.key === 'Enter') {
      const url = draft.trim()
      if (url) command({ type: 'Navigate', url })
      input?.blur()
    } else if (event.key === 'Escape') {
      // Esc здесь только отменяет ввод.
      event.preventDefault()
      draft = navigation.url
      input?.blur()
    }
  }
</script>

<header class="toolbar">
  <nav class="buttons" aria-label="Навигация">
    <button
      type="button"
      title="Назад"
      aria-label="Назад"
      disabled={!navigation.canGoBack}
      onclick={() => command({ type: 'Back' })}
    >
      {@render icon(ICON.back)}
    </button>
    <button
      type="button"
      title="Вперёд"
      aria-label="Вперёд"
      disabled={!navigation.canGoForward}
      onclick={() => command({ type: 'Forward' })}
    >
      {@render icon(ICON.forward)}
    </button>
    <button
      type="button"
      title="Обновить"
      aria-label="Обновить"
      onclick={() => command({ type: 'Reload' })}
    >
      {@render icon(ICON.reload)}
    </button>
  </nav>

  <input
    bind:this={input}
    class="address"
    type="text"
    value={shown}
    oninput={(event) => (draft = event.currentTarget.value)}
    onfocus={onFocus}
    onblur={onBlur}
    onkeydown={onKeydown}
    placeholder="Введите адрес"
    aria-label="Адресная строка"
    spellcheck="false"
    autocomplete="off"
    autocapitalize="off"
  />

  {#if navigation.loading}
    <div class="progress" role="progressbar" aria-label="Загрузка страницы"></div>
  {/if}
</header>

{#snippet icon(path: string)}
  <svg
    width="16"
    height="16"
    viewBox="0 0 16 16"
    aria-hidden="true"
    fill="none"
    stroke="currentColor"
    stroke-width="1.5"
    stroke-linecap="round"
    stroke-linejoin="round"
  >
    <path d={path} />
  </svg>
{/snippet}

<style>
  .toolbar {
    position: relative;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    height: 44px; /* панель навигации: 44 из UI_BAR_HEIGHT в crates/engine/src/mac/browser.rs */
    padding: 0 var(--space-2);
    background: var(--surface);
    border-bottom: 1px solid var(--border);
    user-select: none;
    -webkit-user-select: none;
  }

  .buttons {
    display: flex;
    gap: var(--space-1);
  }

  button {
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--text-secondary);
    cursor: pointer;
    transition:
      transform var(--duration-fast) var(--ease),
      opacity var(--duration-fast) var(--ease);
  }

  button:hover:not(:disabled) {
    background: var(--fill-hover);
    color: var(--text);
  }

  button:active:not(:disabled) {
    background: var(--fill-active);
    transform: scale(0.94);
  }

  button:disabled {
    opacity: 0.35;
    cursor: default;
  }

  button:focus-visible,
  .address:focus-visible {
    outline: 2px solid var(--focus-ring);
    outline-offset: 1px;
  }

  .address {
    flex: 1;
    min-width: 0;
    height: 30px;
    padding: 0 var(--space-3);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg);
    color: var(--text);
    font: inherit;
    font-size: var(--text-base);
    user-select: text;
    -webkit-user-select: text;
  }

  .address::placeholder {
    color: var(--text-muted);
  }

  .address::selection {
    background: var(--selection);
  }

  /* Индикатор загрузки: полоска внизу панели. Анимация только transform и только пока
     идёт загрузка; при «Уменьшить движение» и в режиме экономии — статичная полоса. */
  .progress {
    position: absolute;
    left: 0;
    right: 0;
    bottom: -1px;
    height: 2px;
    background: var(--accent);
    transform-origin: left;
    animation: loading 1.2s var(--ease) infinite;
  }

  @keyframes loading {
    from {
      transform: translateX(-100%) scaleX(0.4);
    }
    to {
      transform: translateX(100%) scaleX(0.4);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .progress {
      animation: none;
      opacity: 0.6;
    }
  }

  :global(:root.power-saving) .progress {
    animation: none;
    opacity: 0.6;
  }
</style>
