<script lang="ts">
  /*
   * Название, адрес и папка закладки. Одна форма для диалога страницы и для окошка у звёздочки
   * (там адрес не меняют: `address={false}`).
   */
  import { tick, untrack } from 'svelte'
  import { bookmarkUrl, type FolderOption } from './tree'
  import type { BookmarkDraft } from './types'

  let {
    draft,
    folders,
    moving = false,
    address = draft.url !== null && !moving,
    save,
    cancel,
    onsave,
    oncancel,
  }: {
    draft: BookmarkDraft
    folders: FolderOption[]
    address?: boolean
    /** Только выбор папки. */
    moving?: boolean
    /** Подписи кнопок. */
    save: string
    cancel: string
    onsave: (draft: BookmarkDraft) => void
    oncancel: () => void
  } = $props()

  const id = $props.id()
  // Форму открывают заново для каждой закладки.
  const initial = untrack(() => draft)
  let title = $state(initial.title)
  let url = $state(initial.url ?? '')
  // У <select> значение строковое, верхний уровень — пустая строка.
  let parent = $state(initial.parent ?? '')
  let checked = $state(false)

  // Адрес, который не трогали, остаётся как есть: из другого браузера приходят и не http.
  const parsed = $derived(url === (initial.url ?? '') && url ? initial.url : address ? bookmarkUrl(url) : initial.url)
  const noTitle = $derived(!title.trim() && initial.url === null)
  const badUrl = $derived(address && parsed === null)

  let form: HTMLFormElement
  $effect(() => {
    const field = form.elements.namedItem(untrack(() => moving) ? 'parent' : 'title') as HTMLInputElement | HTMLSelectElement
    // Форма внутри <dialog> появляется раньше, чем он открывается и сам ставит фокус.
    void tick().then(() => {
      field.focus()
      if (field instanceof HTMLInputElement) field.select()
    })
  })

  function submit(e: SubmitEvent) {
    e.preventDefault()
    checked = true
    if (noTitle || badUrl) {
      ;(form.elements.namedItem(noTitle ? 'title' : 'url') as HTMLInputElement).focus()
      return
    }
    onsave({ id: initial.id, parent: parent || null, title: title.trim(), url: parsed })
  }
</script>

<form bind:this={form} onsubmit={submit} novalidate>
  {#if !moving}
    <label for="{id}-title">Название</label>
    <input
      id="{id}-title"
      name="title"
      type="text"
      autocomplete="off"
      bind:value={title}
      aria-invalid={checked && noTitle}
      aria-describedby={checked && noTitle ? `${id}-title-error` : undefined}
    />
    {#if checked && noTitle}<span class="error" id="{id}-title-error">Введите название папки</span>{/if}
  {/if}

  {#if address}
    <label for="{id}-url">Адрес</label>
    <input
      id="{id}-url"
      name="url"
      type="text"
      inputmode="url"
      autocomplete="off"
      spellcheck="false"
      bind:value={url}
      aria-invalid={checked && badUrl}
      aria-describedby={checked && badUrl ? `${id}-url-error` : undefined}
    />
    {#if checked && badUrl}<span class="error" id="{id}-url-error">Введите адрес сайта, например example.org</span>{/if}
  {/if}

  <label for="{id}-parent">Папка</label>
  <select id="{id}-parent" name="parent" bind:value={parent}>
    {#each folders as f (f.id)}
      <option value={f.id ?? ''}>{'\u2003'.repeat(f.depth)}{f.title}</option>
    {/each}
  </select>

  <div class="actions">
    <button type="button" class="btn" onclick={oncancel}>{cancel}</button>
    <button type="submit" class="btn primary">{save}</button>
  </div>
</form>

<style>
  form {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
  }

  label {
    margin: var(--space-3) 0 6px;
    font-weight: var(--weight-medium);
  }

  label:first-child {
    margin-top: 0;
  }

  select {
    width: 100%;
    height: 34px;
    padding: 0 var(--space-2);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius);
    background: var(--bg);
    color: var(--text);
    font: inherit;
  }

  select:focus-visible {
    outline: 2px solid var(--focus-ring);
    outline-offset: 2px;
  }

  .error {
    margin-top: var(--space-1);
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--space-2);
    margin-top: var(--space-5);
  }
</style>
