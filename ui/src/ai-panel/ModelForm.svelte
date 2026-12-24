<script lang="ts">
  /*
   * Подключение модели. Введённый ключ живёт только в этой форме: сохранённый ключ
   * интерфейс не получает и показать не может, его можно лишь заменить.
   */
  import { tick, untrack } from 'svelte'
  import Icon from './Icon.svelte'
  import { draftOf, emptyDraft, PRESETS, PROVIDERS, validateDraft, type DraftErrors } from './models'
  import type { ModelDraft, ModelInfo, TestResult } from './types'

  let {
    model,
    ontest,
    onsave,
    ondelete,
    onback,
  }: {
    model: ModelInfo | null
    ontest: (draft: ModelDraft) => Promise<TestResult>
    onsave: (draft: ModelDraft) => void
    ondelete: (id: string) => void
    onback: () => void
  } = $props()

  // Форму открывают заново для каждой модели, начальные значения дальше не меняются.
  const saved = untrack(() => model)
  let draft = $state<ModelDraft>(saved ? draftOf(saved) : emptyDraft())
  let checked = $state(false)
  let test = $state<'idle' | 'running' | TestResult>('idle')
  let form: HTMLFormElement
  let heading: HTMLElement
  let run = 0

  $effect(() => heading.focus())

  const errors = $derived<DraftErrors>(checked ? validateDraft(draft, saved) : {})
  const hint = $derived(PROVIDERS.find((p) => p.kind === draft.kind)!.hint)
  const result = $derived(typeof test === 'object' ? test : null)

  /** Любая правка отменяет результат прошлой проверки. */
  function changed() {
    run++
    test = 'idle'
  }

  async function valid(): Promise<boolean> {
    checked = true
    if (!Object.keys(validateDraft(draft, saved)).length) return true
    await tick()
    form.querySelector<HTMLElement>('[aria-invalid="true"]')?.focus()
    return false
  }

  async function check() {
    if (test === 'running' || !(await valid())) return
    const mine = ++run
    test = 'running'
    const answer = await ontest($state.snapshot(draft)).catch(
      (): TestResult => ({ ok: false, message: 'Не удалось проверить подключение' }),
    )
    if (mine === run) test = answer
  }

  async function save(e: SubmitEvent) {
    e.preventDefault()
    if (!(await valid())) return
    onsave($state.snapshot(draft))
    draft.apiKey = ''
  }
</script>

{#snippet problem(id: string, text: string | undefined)}
  {#if text}<span class="error" {id}>{text}</span>{/if}
{/snippet}

<div class="view">
  <div class="top">
    <button type="button" class="icon-btn" aria-label="Назад к чату" title="Назад" onclick={onback}
      ><Icon name="back" /></button
    >
    <h2 tabindex="-1" bind:this={heading}>{saved ? 'Настройка модели' : 'Подключить модель'}</h2>
  </div>

  <form bind:this={form} onsubmit={save} oninput={changed} novalidate>
    <fieldset>
      <legend>Провайдер</legend>
      <div class="seg">
        {#each PROVIDERS as p (p.kind)}
          <label class:on={draft.kind === p.kind}>
            <input type="radio" name="kind" value={p.kind} bind:group={draft.kind} />{p.name}
          </label>
        {/each}
      </div>
    </fieldset>

    {#if draft.kind === 'compatible'}
      <div class="field">
        <label for="ai-url">Адрес сервера</label>
        <input
          id="ai-url"
          type="url"
          bind:value={draft.baseUrl}
          placeholder="http://localhost:11434/v1"
          autocomplete="off"
          spellcheck="false"
          aria-invalid={!!errors.baseUrl}
          aria-describedby={errors.baseUrl ? 'ai-url-error' : 'ai-url-hint'}
        />
        {@render problem('ai-url-error', errors.baseUrl)}
        <span class="help" id="ai-url-hint">Любой сервер с API в формате OpenAI. Нужен https://, для сервера на этом Mac подойдёт http://localhost</span>
        <div class="presets">
          {#each PRESETS as p (p.name)}
            <button
              type="button"
              onclick={() => {
                draft.baseUrl = p.baseUrl
                changed()
              }}>{p.name}</button
            >
          {/each}
        </div>
      </div>
    {/if}

    <div class="field">
      <label for="ai-key">Ключ API{#if draft.kind === 'compatible'}<span class="optional">необязательно</span>{/if}</label>
      <input
        id="ai-key"
        type="password"
        bind:value={draft.apiKey}
        placeholder={saved?.hasKey ? 'Сохранён. Введите новый, чтобы заменить' : 'Вставьте ключ'}
        autocomplete="off"
        aria-invalid={!!errors.apiKey}
        aria-describedby={errors.apiKey ? 'ai-key-error' : 'ai-key-hint'}
      />
      {@render problem('ai-key-error', errors.apiKey)}
      <span class="help" id="ai-key-hint">Хранится в Связке ключей macOS. После сохранения посмотреть его нельзя</span>
    </div>

    <div class="field">
      <label for="ai-model">Модель</label>
      <input
        id="ai-model"
        type="text"
        list="ai-models"
        bind:value={draft.model}
        placeholder={hint}
        autocomplete="off"
        spellcheck="false"
        aria-invalid={!!errors.model}
        aria-describedby={errors.model ? 'ai-model-error' : undefined}
      />
      <datalist id="ai-models">
        {#each result?.ok ? result.models : [] as name (name)}<option value={name}></option>{/each}
      </datalist>
      {@render problem('ai-model-error', errors.model)}
    </div>

    <div class="field">
      <label for="ai-name">Название в списке<span class="optional">необязательно</span></label>
      <input id="ai-name" type="text" bind:value={draft.name} placeholder={draft.model || 'Как у модели'} autocomplete="off" />
    </div>

    <div class="test" role="status">
      {#if test === 'running'}
        <span class="muted">Проверяю подключение…</span>
      {:else if result?.ok}
        <span class="ok"><Icon name="check" size={14} />Подключение работает</span>
      {:else if result}
        <span class="bad"><Icon name="warning" size={14} />{result.message}</span>
      {/if}
    </div>

    <div class="buttons">
      <button type="button" class="btn" onclick={check} aria-disabled={test === 'running'}>Проверить</button>
      <button type="submit" class="btn primary">Сохранить</button>
    </div>
    {#if saved}
      <button type="button" class="btn quiet delete" onclick={() => ondelete(saved.id)}
        ><Icon name="trash" size={14} />Удалить модель и ключ</button
      >
    {/if}
  </form>
</div>

<style>
  .view {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
  }

  .top {
    display: flex;
    flex: none;
    align-items: center;
    gap: var(--space-1);
    padding: 0 var(--space-3) var(--space-2);
  }

  h2 {
    margin: 0;
    outline: 0;
    font-size: var(--text-md);
    font-weight: var(--weight-semibold);
  }

  form {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    align-content: start;
    gap: var(--space-5);
    flex: 1;
    padding: var(--space-2) var(--space-4) var(--space-5);
    overflow-y: auto;
  }

  fieldset {
    min-width: 0;
    margin: 0;
    padding: 0;
    border: 0;
  }

  legend,
  .field label {
    padding: 0;
    font-weight: var(--weight-medium);
  }

  .optional {
    margin-left: var(--space-2);
    color: var(--text-muted);
    font-weight: var(--weight-regular);
  }

  .seg {
    display: flex;
    margin-top: 6px;
    padding: 2px;
    border-radius: var(--radius);
    background: var(--fill-hover);
  }

  .seg label {
    position: relative;
    flex: 1;
    padding: 5px var(--space-2);
    border-radius: var(--radius-sm);
    color: var(--text-secondary);
    text-align: center;
  }

  .seg input {
    position: absolute;
    inset: 0;
    margin: 0;
    opacity: 0;
  }

  .seg .on {
    background: var(--surface-overlay);
    box-shadow: var(--shadow-sm);
    color: var(--text);
  }

  .seg label:has(:focus-visible) {
    outline: 2px solid var(--focus-ring);
  }

  .field {
    display: grid;
    gap: 6px;
  }

  .field input {
    width: 100%;
    height: 34px;
    padding: 0 var(--space-3);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius);
    background: var(--bg);
    color: var(--text);
    font: inherit;
  }

  .field input::placeholder {
    color: var(--text-muted);
  }

  .field input:focus-visible {
    outline: 2px solid var(--focus-ring);
    outline-offset: -1px;
  }

  .field input[aria-invalid='true'] {
    border-color: var(--danger-text);
  }

  .help {
    color: var(--text-muted);
    font-size: var(--text-sm);
  }

  .error,
  .bad {
    color: var(--danger-text);
    font-size: var(--text-sm);
  }

  .presets {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .presets button {
    padding: 2px var(--space-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-full);
    background: transparent;
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  .presets button:hover {
    background: var(--fill-hover);
    color: var(--text);
  }

  .test {
    min-height: 20px;
    margin: calc(var(--space-2) * -1) 0;
  }

  .test span {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .muted {
    color: var(--text-secondary);
  }

  .ok {
    color: var(--success-text);
  }

  .buttons {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--space-2);
  }

  .delete {
    justify-self: center;
    margin-top: calc(var(--space-2) * -1);
  }

  .delete:hover {
    color: var(--danger-text);
  }
</style>
