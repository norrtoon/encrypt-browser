<script lang="ts">
  /*
   * Адресная строка. В покое: замок, домен выделен, остальной адрес приглушён.
   * У страниц самого браузера вместо замка пометка «Encrypt» и название страницы.
   * При фокусе — полный URL, выделенный целиком. Enter → onnavigate, Esc — отмена.
   * Стрелки выбирают подсказку, Enter открывает выбранную, Esc сначала закрывает список.
   * Если адрес не поддерживается (`reject`), ввод остаётся в поле с пояснением справа.
   */
  import { onDestroy, type Snippet } from 'svelte'
  import type { Suggestions } from '../suggest/suggestions.svelte'
  import Icon from './Icon.svelte'
  import { internalPage, urlParts } from './url'

  let {
    url,
    onedit,
    label = 'Адресная строка',
    compact = false,
    autofocus = false,
    suggestions,
    onnavigate,
    trailing,
  }: {
    url: string
    onedit?: () => void
    label?: string
    /** Узкий вариант для боковой панели: только домен. */
    compact?: boolean
    /** Сфокусироваться при появлении (новая вкладка). */
    autofocus?: boolean
    /** Список под строкой. */
    suggestions?: Suggestions
    onnavigate: (input: string) => void
    /** Кнопки справа внутри поля (блокировщик, закладка). */
    trailing?: Snippet
  } = $props()

  let input: HTMLInputElement
  let bar: HTMLElement
  let editing = $state(false)
  let draft = $state('')
  /** Ввод отклонён: показываем его, а не адрес страницы, даже без фокуса. */
  let rejected = $state(false)
  const showDraft = $derived(editing || rejected)
  const parts = $derived(urlParts(url))
  const internal = $derived(internalPage(url))

  export function focus(select = false) {
    input.focus()
    if (select) input.select()
  }

  /** Последний отправленный ввод не поддерживается: возвращаем его в поле. */
  export function reject() {
    rejected = true
    input.focus()
  }

  // Страница сменилась: отклонённый ввод больше не к месту.
  $effect(() => {
    void url
    rejected = false
  })

  function startEditing() {
    if (editing) return
    onedit?.()
    if (!rejected) draft = url
    editing = true
    suggestions?.start(() => bar.getBoundingClientRect())
    // Выделить весь адрес после того, как значение подставлено.
    queueMicrotask(() => input.select())
  }

  function stopEditing() {
    if (!editing) return
    editing = false
    suggestions?.stop()
  }
  // Сменилась вкладка: поле исчезает без события blur.
  onDestroy(stopEditing)

  function onkeydown(e: KeyboardEvent) {
    // Enter, Esc и стрелки сейчас относятся к составлению иероглифа.
    if (e.isComposing) return
    if ((e.key === 'ArrowDown' || e.key === 'ArrowUp') && suggestions?.open) {
      e.preventDefault()
      suggestions.move(e.key === 'ArrowDown' ? 1 : -1)
    } else if (e.key === 'Enter' && suggestions?.pick(e.metaKey)) {
      e.preventDefault()
      rejected = false
      input.blur()
    } else if (e.key === 'Escape' && suggestions?.open) {
      e.preventDefault()
      suggestions.close()
    } else if (e.key === 'Enter') {
      e.preventDefault()
      const value = draft.trim()
      stopEditing()
      rejected = false
      input.blur()
      if (value) onnavigate(value)
    } else if (e.key === 'Escape') {
      e.preventDefault()
      draft = url
      stopEditing()
      rejected = false
      input.blur()
    }
  }

  $effect(() => {
    if (autofocus) input.focus()
  })
</script>

<div bind:this={bar} class="address" class:editing class:rejected class:compact>
  <span class="lead" class:own={internal && !showDraft} aria-hidden="true">
    {#if showDraft || !parts}
      <Icon name="search" size={14} />
    {:else if internal}
      Encrypt
    {:else}
      <Icon name={parts.secure ? 'lock' : 'unlock'} size={14} />
    {/if}
  </span>

  <div class="field">
    <input
      bind:this={input}
      type="text"
      value={showDraft ? draft : url}
      oninput={(e) => {
        draft = e.currentTarget.value
        rejected = false
        suggestions?.input(draft)
      }}
      onfocus={startEditing}
      onblur={stopEditing}
      {onkeydown}
      placeholder="Поиск или адрес сайта"
      aria-label={label}
      aria-invalid={rejected}
      aria-describedby={rejected ? 'address-error' : undefined}
      spellcheck="false"
      autocomplete="off"
      autocapitalize="off"
    />
    {#if !showDraft && parts}
      <!-- Красивое отображение адреса поверх поля; клики проходят в input. -->
      <span class="pretty" aria-hidden="true">
        <span class="host">{internal?.name ?? parts.host}</span>{#if !compact}<span class="rest">{parts.rest}</span>{/if}
      </span>
    {/if}
  </div>

  {#if rejected}
    <span class="error" id="address-error" role="alert">Адрес не поддерживается</span>
  {/if}

  {#if suggestions}
    <!-- Список в другом окошке, связать его с полем через ARIA нельзя. -->
    <span class="sr-only" role="status">{editing ? suggestions.spoken : ''}</span>
  {/if}

  {#if trailing}
    <span class="trailing">{@render trailing()}</span>
  {/if}
</div>

<style>
  .address {
    position: relative;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    min-width: 0;
    height: 30px;
    padding: 0 var(--space-1) 0 var(--space-3);
    border-radius: var(--radius);
    background: var(--fill-hover);
    color: var(--text-secondary);
    container-type: inline-size;
  }

  /* Кольцо фокуса — отдельный слой с opacity, без анимации цвета. */
  .address::after {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: inherit;
    box-shadow:
      0 0 0 2px var(--focus-ring),
      var(--accent-glow);
    background: var(--surface-raised);
    opacity: 0;
    z-index: 0;
    transition: opacity var(--duration-fast) var(--ease);
    pointer-events: none;
  }

  .address.editing::after {
    opacity: 1;
  }

  .address > :global(*) {
    position: relative;
    z-index: 1;
  }

  .lead {
    display: grid;
    flex: none;
    color: var(--text-muted);
  }

  /* Пометка служебной страницы: ни замка, ни предупреждения. */
  .own {
    margin-left: calc(var(--space-1) * -1);
    padding: 1px var(--space-2);
    border-radius: var(--radius-full);
    background: var(--fill-active);
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  .field {
    position: relative;
    flex: 1;
    min-width: 0;
    height: 100%;
  }

  input {
    width: 100%;
    height: 100%;
    padding: 0;
    border: 0;
    outline: none;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: var(--text-base);
  }

  input::placeholder {
    color: var(--text-muted);
  }

  input::selection {
    background: var(--selection);
  }

  /* Пока не редактируем, настоящий текст поля скрыт, виден «красивый» адрес. */
  .address:not(.editing, .rejected) input:not(:placeholder-shown) {
    color: transparent;
  }

  .pretty {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    overflow: hidden;
    white-space: nowrap;
    font-size: var(--text-base);
    pointer-events: none;
    mask-image: linear-gradient(to right, black calc(100% - 24px), transparent);
  }

  .host {
    color: var(--text);
  }

  .rest {
    color: var(--text-muted);
  }

  /* Узкое поле: только домен. */
  @container (max-width: 260px) {
    .rest {
      display: none;
    }
  }

  .error {
    flex: none;
    padding-right: var(--space-2);
    color: var(--danger-text);
    font-size: var(--text-sm);
  }

  /* Точнее, чем `.address > *`: иначе строка заняла бы место в поле. */
  .address > .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }

  .trailing {
    display: flex;
    align-items: center;
    flex: none;
  }

  .compact {
    height: 28px;
    padding-left: var(--space-2);
  }
</style>
