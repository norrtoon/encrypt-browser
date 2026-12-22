<script lang="ts">
  /* Свой поисковик: добавить, изменить, удалить. */
  import { untrack } from 'svelte'
  import Dialog from './Dialog.svelte'
  import { errorText, exampleUrl, validateEngine } from './engineTemplate'
  import type { EngineDraft, EngineOption } from './types'

  let {
    engine,
    isSelected,
    onsave,
    ondelete,
    onclose,
  }: {
    /** null — добавить новый. */
    engine: EngineOption | null
    /** Сейчас это поисковик по умолчанию. */
    isSelected: boolean
    onsave: (draft: EngineDraft) => Promise<string | null>
    ondelete: (id: string) => void
    onclose: () => void
  } = $props()

  // Диалог открывают заново для каждого поисковика.
  const saved = untrack(() => engine)
  let name = $state(saved?.name ?? '')
  let template = $state(saved?.template ?? '')
  let checked = $state(false)
  let saving = $state(false)
  /** Отказ ядра: его слово последнее. */
  let refused = $state<string | null>(null)
  let nameInput: HTMLInputElement
  let templateInput: HTMLInputElement

  const error = $derived(validateEngine(name, template))
  const nameError = $derived(checked && error === 'EmptyName' ? errorText(error) : null)
  const templateError = $derived(refused ?? (checked && error && error !== 'EmptyName' ? errorText(error) : null))
  // Пример полезен, как только адрес верен, даже если названия ещё нет.
  const example = $derived(validateEngine('x', template) ? null : exampleUrl(template, 'погода'))

  async function submit(e: SubmitEvent) {
    e.preventDefault()
    checked = true
    if (saving) return
    if (error) {
      ;(error === 'EmptyName' ? nameInput : templateInput).focus()
      return
    }
    saving = true
    refused = await onsave({ id: saved?.id ?? null, name: name.trim(), template: template.trim() }).catch(
      () => 'Не удалось сохранить. Попробуйте ещё раз',
    )
    saving = false
    if (refused) templateInput.focus()
    else onclose()
  }
</script>

<Dialog title={saved ? 'Изменить поисковик' : 'Добавить поисковик'} {onclose}>
  <form onsubmit={submit} novalidate>
    <div class="field">
      <label for="engine-name">Название</label>
      <input
        id="engine-name"
        type="text"
        bind:this={nameInput}
        bind:value={name}
        autocomplete="off"
        aria-invalid={!!nameError}
        aria-describedby={nameError ? 'engine-name-error' : undefined}
      />
      {#if nameError}<span class="error" id="engine-name-error">{nameError}</span>{/if}
    </div>
    <div class="field">
      <label for="engine-template">Адрес поиска</label>
      <input
        id="engine-template"
        type="url"
        bind:this={templateInput}
        bind:value={template}
        placeholder="https://example.org/search?q=%s"
        autocomplete="off"
        spellcheck="false"
        aria-invalid={!!templateError}
        aria-describedby={templateError ? 'engine-template-error engine-template-help' : 'engine-template-help'}
        oninput={() => (refused = null)}
      />
      {#if templateError}<span class="error" id="engine-template-error">{templateError}</span>{/if}
      <span class="help" id="engine-template-help">
        {#if example}Запрос «погода» откроет {example}{:else}Поставьте %s там, где в адресе стоит запрос{/if}
      </span>
    </div>
    <div class="actions">
      {#if saved}
        <button
          type="button"
          class="btn quiet delete"
          title={isSelected ? 'Поисковиком по умолчанию станет Google' : undefined}
          onclick={() => {
            ondelete(saved.id)
            onclose()
          }}>Удалить</button
        >
      {/if}
      <button type="button" class="btn" onclick={onclose}>Отмена</button>
      <button type="submit" class="btn primary" disabled={saving}>{saved ? 'Сохранить' : 'Добавить'}</button>
    </div>
    {#if saved && isSelected}
      <p class="help note">Сейчас это поисковик по умолчанию. После удаления им станет Google.</p>
    {/if}
  </form>
</Dialog>

<style>
  .field {
    display: grid;
    gap: 6px;
  }

  .field + .field {
    margin-top: var(--space-4);
  }

  label {
    font-weight: var(--weight-medium);
  }

  .help {
    overflow-wrap: anywhere;
  }

  .delete {
    margin-right: auto;
  }

  .note {
    margin: var(--space-3) 0 0;
  }
</style>
