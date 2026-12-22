<script lang="ts">
  /*
   * Крупное поле поиска. Enter — поиск выбранным поисковиком или переход, если введён
   * адрес. Слева — переключатель поисковика. При открытии фокус не берёт: на новой
   * вкладке ввод идёт в адресную строку, и два поля не должны выглядеть активными.
   */
  import Icon from '../chrome/Icon.svelte'
  import { dismiss } from './dismiss'
  import EngineBadge from './EngineBadge.svelte'
  import { destination, engineChoices, type SearchEngine } from './engines'

  let {
    engine,
    browserEngine,
    onengine,
    ongo,
  }: {
    engine: SearchEngine
    /** Поисковик, выбранный в браузере. */
    browserEngine: SearchEngine
    onengine: (engine: SearchEngine) => void
    /** Переход по адресу (в приложении — location.assign). */
    ongo: (url: string) => void
  } = $props()

  let input: HTMLInputElement
  let value = $state('')
  let menuOpen = $state(false)
  let menu: HTMLElement | undefined = $state()

  /** Введён адрес, который браузер не открывает. */
  let unsupported = $state(false)
  /** Клавиатура у страницы. Поле остаётся `:focus`, и когда ввод ушёл в адресную строку. */
  let pageFocused = $state(document.hasFocus())

  function submit(e: SubmitEvent) {
    e.preventDefault()
    const target = destination(value, engine)
    unsupported = target?.kind === 'unsupported'
    if (target?.kind === 'open') ongo(target.url)
  }

  function choose(choice: SearchEngine) {
    onengine(choice)
    menuOpen = false
    input.focus()
  }

  function openMenu() {
    menuOpen = !menuOpen
    if (menuOpen) queueMicrotask(() => menu?.querySelector<HTMLElement>('[aria-checked="true"]')?.focus())
  }

  /* Стрелки внутри списка поисковиков. */
  function onMenuKey(e: KeyboardEvent) {
    const items = [...(menu?.querySelectorAll<HTMLElement>('[role="menuitemradio"]') ?? [])]
    const i = items.indexOf(document.activeElement as HTMLElement)
    const step = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0
    if (step) {
      e.preventDefault()
      items[(i + step + items.length) % items.length]?.focus()
    }
  }
</script>

<svelte:window onfocus={() => (pageFocused = true)} onblur={() => (pageFocused = false)} />

<form class="search" class:page-focused={pageFocused} role="search" onsubmit={submit}>
  <div class="engine-wrap">
    <button
      type="button"
      class="engine"
      aria-haspopup="menu"
      aria-expanded={menuOpen}
      aria-label="Поисковик: {engine.name}. Сменить"
      title="Сменить поисковик"
      onclick={openMenu}
    >
      <EngineBadge {engine} />
      <span class="chevron"><Icon name="chevron" size={12} /></span>
    </button>

    {#if menuOpen}
      <div
        class="menu"
        role="menu"
        tabindex="-1"
        aria-label="Поисковик"
        bind:this={menu}
        use:dismiss={() => (menuOpen = false)}
        onkeydown={onMenuKey}
      >
        {#each engineChoices(browserEngine) as e (e.id)}
          <button type="button" role="menuitemradio" aria-checked={e.id === engine.id} onclick={() => choose(e)}>
            <EngineBadge engine={e} size={18} />
            <span>{e.name}</span>
            {#if e.id === engine.id}<span class="check">✓</span>{/if}
          </button>
        {/each}
      </div>
    {/if}
  </div>

  <input
    bind:this={input}
    bind:value
    type="text"
    name="q"
    placeholder="Поиск в {engine.name} или адрес сайта"
    aria-label="Поиск или адрес сайта"
    autocomplete="off"
    autocapitalize="off"
    spellcheck="false"
    enterkeyhint="go"
    aria-invalid={unsupported}
    aria-describedby={unsupported ? 'search-error' : undefined}
    oninput={() => (unsupported = false)}
  />

  <button type="submit" class="go" aria-label="Найти" title="Найти" disabled={!value.trim()}>
    <Icon name="search" />
  </button>

  {#if unsupported}<p class="error" id="search-error" role="alert">Адрес не поддерживается</p>{/if}
</form>

<style>
  .search {
    position: relative;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    width: 100%;
    height: 56px;
    padding: 0 var(--space-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-full);
    background: var(--surface-raised);
    box-shadow: var(--shadow);
  }

  /* Кольцо фокуса и свечение — отдельный слой, включается через opacity. */
  .search::after {
    content: '';
    position: absolute;
    inset: -1px;
    border-radius: inherit;
    box-shadow:
      0 0 0 2px var(--focus-ring),
      var(--accent-glow);
    opacity: 0;
    transition: opacity var(--duration-fast) var(--ease);
    pointer-events: none;
  }

  .search.page-focused:focus-within::after {
    opacity: 1;
  }

  input {
    flex: 1;
    min-width: 0;
    height: 100%;
    padding: 0;
    border: 0;
    outline: none;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: var(--text-md);
  }

  input::placeholder {
    color: var(--text-muted);
  }

  /* Под полем, поверх отступа: страница не сдвигается. */
  .error {
    position: absolute;
    top: calc(100% + var(--space-1));
    left: var(--space-4);
    margin: 0;
    padding: 0 var(--space-2);
    border-radius: var(--radius-sm);
    background: var(--surface-overlay);
    color: var(--danger-text);
    font-size: var(--text-base);
    line-height: 24px;
  }

  .engine-wrap {
    position: relative;
  }

  .engine,
  .go {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    height: 40px;
    padding: 0 var(--space-2);
    border: 0;
    border-radius: var(--radius-full);
    background: transparent;
    color: var(--text-secondary);
    font: inherit;
  }

  .engine::before,
  .go::before {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: inherit;
    background: var(--fill-hover);
    opacity: 0;
    transition: opacity var(--duration-fast) var(--ease);
  }

  .engine:hover::before,
  .go:hover:not(:disabled)::before,
  .engine[aria-expanded='true']::before {
    opacity: 1;
  }

  .engine > *,
  .go > :global(*) {
    position: relative;
  }

  .chevron {
    display: grid;
    color: var(--text-muted);
    transform: rotate(90deg);
  }

  .go {
    width: 40px;
    justify-content: center;
    padding: 0;
  }

  .go:disabled {
    opacity: 0.4;
  }

  .engine:focus-visible,
  .go:focus-visible,
  .menu button:focus-visible {
    outline: 2px solid var(--focus-ring);
    outline-offset: 1px;
  }

  .menu {
    position: absolute;
    top: calc(100% + var(--space-2));
    left: 0;
    z-index: 10;
    display: grid;
    min-width: 220px;
    padding: var(--space-1);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--surface-overlay);
    box-shadow: var(--shadow-lg);
    transform-origin: top left;
    animation: pop-in var(--duration-fast) var(--ease);
  }

  .menu button {
    position: relative;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    height: 34px;
    padding: 0 var(--space-2);
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--text);
    font: inherit;
    text-align: left;
  }

  .menu button::before {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: inherit;
    background: var(--fill-hover);
    opacity: 0;
  }

  .menu button:hover::before {
    opacity: 1;
  }

  .menu button > * {
    position: relative;
  }

  .menu button span:nth-child(2) {
    flex: 1;
  }

  .check {
    color: var(--accent-text);
  }

  @keyframes pop-in {
    from {
      opacity: 0;
      transform: scale(0.96) translateY(-4px);
    }
  }
</style>
