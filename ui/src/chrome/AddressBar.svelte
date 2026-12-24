<script lang="ts">
  /*
   * Адресная строка. В покое: замок, домен выделен, остальной адрес приглушён.
   * У страниц самого браузера вместо замка пометка «Encrypt» и название страницы.
   * При фокусе — полный URL, выделенный целиком. Enter → onnavigate, Esc — отмена.
   * Если адрес не поддерживается (`reject`), ввод остаётся в поле с пояснением справа.
   */
  import type { Snippet } from 'svelte'
  import Icon from './Icon.svelte'
  import { internalPage, urlParts } from './url'

  let {
    url,
    compact = false,
    autofocus = false,
    onnavigate,
    trailing,
  }: {
    url: string
    /** Узкий вариант для боковой панели: только домен. */
    compact?: boolean
    /** Сфокусироваться при появлении (новая вкладка). */
    autofocus?: boolean
    onnavigate: (input: string) => void
    /** Кнопки справа внутри поля (блокировщик, закладка). */
    trailing?: Snippet
  } = $props()

  let input: HTMLInputElement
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
    if (!rejected) draft = url
    editing = true
    // Выделить весь адрес после того, как значение подставлено.
    queueMicrotask(() => input.select())
  }

  function stopEditing() {
    editing = false
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Enter') {
      e.preventDefault()
      const value = draft.trim()
      editing = false
      rejected = false
      input.blur()
      if (value) onnavigate(value)
    } else if (e.key === 'Escape') {
      e.preventDefault()
      draft = url
      editing = false
      rejected = false
      input.blur()
    }
  }

  $effect(() => {
    if (autofocus) input.focus()
  })
</script>

<div class="address" class:editing class:rejected class:compact>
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
      }}
      onfocus={startEditing}
      onblur={stopEditing}
      {onkeydown}
      placeholder="Поиск или адрес сайта"
      aria-label="Адресная строка"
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
