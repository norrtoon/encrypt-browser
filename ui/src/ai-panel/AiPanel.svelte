<script lang="ts">
  /*
   * Панель ИИ: шапка, чат, плашка управления, поле запроса; форма модели открывается на месте чата.
   * Данные приходят пропсами, действия уходят в AiActions. Своё здесь только состояние вида:
   * черновик запроса и открытая форма.
   */
  import './panel.css'
  import Chat from './Chat.svelte'
  import Composer from './Composer.svelte'
  import ControlBar from './ControlBar.svelte'
  import Icon from './Icon.svelte'
  import ModelForm from './ModelForm.svelte'
  import { isLocal, sourceName } from './models'
  import PanelHeader from './PanelHeader.svelte'
  import type { AiActions, ChatSummary, Message, ModelDraft, ModelInfo, RunState, Suggestion, TabContext } from './types'

  let {
    models,
    modelId,
    chats,
    chatId,
    messages,
    run,
    context,
    suggestions,
    long = false,
    actions,
    initialForm = false,
  }: {
    models: ModelInfo[]
    modelId: string | null
    chats: ChatSummary[]
    chatId: string | null
    messages: Message[]
    run: RunState
    context: TabContext | null
    suggestions: Suggestion[]
    /** Чат близок к пределу контекста модели. */
    long?: boolean
    actions: AiActions
    /** Открыть сразу на форме подключения. */
    initialForm?: boolean
  } = $props()

  // svelte-ignore state_referenced_locally
  let form = $state<{ model: ModelInfo | null } | null>(initialForm ? { model: null } : null)
  let draft = $state('')
  let composer = $state<ReturnType<typeof Composer>>()
  let root: HTMLElement

  const model = $derived(models.find((m) => m.id === modelId) ?? models[0] ?? null)
  const source = $derived(model ? sourceName(model) : '')
  const host = $derived(context && URL.canParse(context.url) ? new URL(context.url).host : 'вкладка')

  // Открыли панель или вернулись из формы — можно сразу печатать.
  $effect(() => composer?.focus())

  // Карточка исчезла вместе с кнопкой в фокусе: фокус уходит в поле, а не теряется.
  let wasConfirming = false
  $effect(() => {
    const now = run === 'confirming'
    if (wasConfirming && !now && (document.activeElement === document.body || !document.activeElement)) composer?.focus()
    wasConfirming = now
  })

  function showConfirm() {
    const title = root.querySelector<HTMLElement>('[data-confirm] h3')
    title?.scrollIntoView({ block: 'center' })
    title?.focus()
  }

  function use(s: Suggestion) {
    if (s.send) actions.onsend(s.prompt)
    else draft = s.prompt
    composer?.focus()
  }

  function save(d: ModelDraft) {
    actions.onsavemodel(d)
    form = null
  }
</script>

<aside class="ai-panel" aria-label="Панель ИИ" bind:this={root}>
  <PanelHeader {models} modelId={model?.id ?? null} {chats} {chatId} {actions} onmodelform={(m) => (form = { model: m })} />

  {#if form}
    {#key form}
      <ModelForm
        model={form.model}
        ontest={actions.ontestmodel}
        onsave={save}
        ondelete={(id) => {
          actions.ondeletemodel(id)
          form = null
        }}
        onback={() => (form = null)}
      />
    {/key}
  {:else if !model}
    <div class="invite">
      <span class="spark"><Icon name="sparkle" size={28} /></span>
      <h2>Подключите модель</h2>
      <p>
        Она ответит на вопросы о странице и выполнит действия в браузере. Подойдёт ключ Anthropic или OpenAI либо модель
        на вашем Mac, например из Ollama.
      </p>
      <button type="button" class="btn primary" onclick={() => (form = { model: null })}>Подключить модель</button>
      <p class="fine">У ИИ нет доступа к вашим паролям.</p>
    </div>
  {:else}
    <Chat {messages} {run} {model} {long} {actions} onform={() => (form = { model })}>
      {#snippet empty()}
        <div class="start">
          <h2>{context?.enabled ? 'Что сделать с этой страницей?' : 'О чём поговорим?'}</h2>
          {#each suggestions as s (s.label)}
            <button type="button" onclick={() => use(s)}>{s.label}</button>
          {/each}
        </div>
      {/snippet}
    </Chat>
  {/if}

  {#if run === 'acting' || run === 'confirming'}
    <!-- Вне чата: «Остановить» видно и при открытой форме, и при прокрутке. -->
    <ControlBar
      {host}
      confirming={run === 'confirming' && !form}
      onstop={actions.onstop}
      onshow={showConfirm}
    />
  {/if}
  {#if model && !form}
    <Composer
      bind:this={composer}
      bind:text={draft}
      {run}
      {context}
      {source}
      local={isLocal(model)}
      onsend={actions.onsend}
      onstop={actions.onstop}
      oncontext={actions.oncontext}
    />
  {/if}
</aside>

<style>
  .ai-panel {
    display: flex;
    flex-direction: column;
    height: 100%;
    color: var(--text);
    cursor: default;
  }

  h2 {
    margin: 0;
    font: var(--weight-semibold) var(--text-lg) / var(--leading-tight) var(--font-display);
    text-wrap: balance;
  }

  .invite {
    display: grid;
    flex: 1;
    align-content: center;
    justify-items: center;
    gap: var(--space-3);
    padding: var(--space-6) var(--space-8) var(--space-10);
    text-align: center;
  }

  .invite p {
    margin: 0 0 var(--space-2);
    color: var(--text-secondary);
    text-wrap: pretty;
  }

  .invite .fine {
    margin: 0;
    color: var(--text-muted);
    font-size: var(--text-sm);
  }

  .spark {
    color: var(--ai-text);
  }

  .start {
    display: grid;
    justify-items: start;
    gap: var(--space-1);
  }

  .start h2 {
    margin-bottom: var(--space-2);
  }

  .start button {
    min-height: 32px;
    margin-left: calc(var(--space-2) * -1);
    padding: 0 var(--space-2);
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--ai-text);
    text-align: left;
  }

  .start button:hover {
    background: var(--ai-soft);
  }
</style>
