<script lang="ts">
  import ConfirmCard from './ConfirmCard.svelte'
  import CopyButton from './CopyButton.svelte'
  import ErrorNotice from './ErrorNotice.svelte'
  import Icon from './Icon.svelte'
  import Markdown from './Markdown.svelte'
  import Steps from './Steps.svelte'
  import Thinking from './Thinking.svelte'
  import type { AiActions, Message, ModelInfo } from './types'

  let {
    message,
    model,
    canRetry,
    actions,
    onform,
  }: { message: Message; model: ModelInfo; canRetry: boolean; actions: AiActions; onform: () => void } = $props()

  const answer = $derived(
    message.role === 'assistant'
      ? message.parts.flatMap((p) => (p.type === 'text' ? [p.text] : [])).join('\n\n')
      : '',
  )
</script>

{#if message.role === 'user'}
  <article class="user" aria-label="Вы">{message.text}</article>
{:else}
  <article class="assistant" aria-label="ИИ" aria-busy={message.status === 'streaming'}>
    {#each message.parts as part, i (i)}
      {#if part.type === 'text'}
        <Markdown text={part.text} onlink={actions.onlink} oncopy={actions.oncopy} />
      {:else if part.type === 'thinking'}
        <Thinking text={part.text} active={message.status === 'streaming' && i === message.parts.length - 1} />
      {:else if part.type === 'steps'}
        <Steps steps={part.steps} />
      {:else}
        <ConfirmCard
          request={part.request}
          state={part.state}
          ondecide={(d) => actions.ondecide(part.request.id, d)}
        />
      {/if}
    {/each}

    {#if message.status === 'streaming' && !message.parts.length}
      <p class="waiting">Думаю…</p>
    {:else if message.status === 'error' && message.error}
      <ErrorNotice
        error={message.error}
        {model}
        onaction={(action) =>
          action === 'form' ? onform() : action === 'newchat' ? actions.onnewchat() : actions.onretry(message.id)}
      />
    {:else if message.status === 'stopped' && ['text', 'thinking'].includes(message.parts.at(-1)?.type ?? 'text')}
      <p class="stopped">Остановлено</p>
    {/if}

    {#if (message.status === 'done' || message.status === 'stopped') && (answer || canRetry)}
      <div class="tools">
        {#if answer}<CopyButton text={answer} label="Копировать ответ" oncopy={actions.oncopy} />{/if}
        {#if canRetry}
          <button
            type="button"
            class="icon-btn"
            aria-label="Ответить заново"
            title="Ответить заново"
            onclick={() => actions.onretry(message.id)}><Icon name="retry" size={14} /></button
          >
        {/if}
      </div>
    {/if}
  </article>
{/if}

<style>
  /* Длинный чат: сообщения за пределами экрана браузер не раскладывает и не рисует. */
  article {
    content-visibility: auto;
    contain-intrinsic-size: auto 120px;
    /* Чтобы кольцо фокуса у края не обрезалось. */
    overflow-clip-margin: var(--space-2);
  }

  .user {
    justify-self: end;
    max-width: 85%;
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-lg) var(--radius-lg) var(--radius-xs) var(--radius-lg);
    background: var(--fill-active);
    overflow-wrap: anywhere;
    white-space: pre-wrap;
  }

  .assistant {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: var(--space-3);
  }

  .waiting,
  .stopped {
    margin: 0;
    color: var(--text-muted);
  }

  .tools {
    display: flex;
    gap: 2px;
    margin: calc(var(--space-2) * -1) 0 0 -7px;
  }
</style>
