<script lang="ts">
  /*
   * Лента чата. Держится у последнего сообщения, пока пользователь сам не прокрутил вверх.
   * Поток не читается вслух по словам: готовый ответ объявляется один раз целиком.
   */
  import type { Snippet } from 'svelte'
  import Icon from './Icon.svelte'
  import { parseMarkdown, plainText } from './markdown'
  import MessageView from './MessageView.svelte'
  import type { AiActions, Message, ModelInfo, RunState } from './types'

  let {
    messages,
    run,
    model,
    long,
    actions,
    onform,
    empty,
  }: {
    messages: Message[]
    run: RunState
    model: ModelInfo
    long: boolean
    actions: AiActions
    onform: () => void
    empty: Snippet
  } = $props()

  let viewport: HTMLElement
  let content: HTMLElement
  let atEnd = $state(true)

  const scrollToEnd = () => {
    viewport.scrollTop = viewport.scrollHeight
  }

  $effect(() => {
    // Срабатывает только при изменении размеров, в покое не работает.
    const observer = new ResizeObserver(() => atEnd && scrollToEnd())
    observer.observe(content)
    observer.observe(viewport)
    return () => observer.disconnect()
  })

  // Своё новое сообщение всегда возвращает к концу.
  const lastUserId = $derived(messages.findLast((m) => m.role === 'user')?.id)
  $effect(() => {
    if (lastUserId) {
      atEnd = true
      scrollToEnd()
    }
  })

  const last = $derived(messages.at(-1))
  const spoken = $derived.by(() => {
    if (run === 'answering') return 'ИИ отвечает'
    if (run === 'acting') return 'ИИ управляет вкладкой'
    if (run === 'confirming') return 'ИИ просит разрешения. Карточка с вопросом в конце чата.'
    if (last?.role !== 'assistant' || last.status === 'error') return ''
    if (last.status === 'stopped') return 'Остановлено'
    const text = last.parts.map((p) => (p.type === 'text' ? plainText(parseMarkdown(p.text)) : '')).join('\n')
    return text.length > 1500 ? `${text.slice(0, 1500)}… Ответ длинный, полностью он в чате.` : text
  })
</script>

<div class="wrap">
  <!-- Прокрутка с клавиатуры. -->
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div
    class="viewport"
    bind:this={viewport}
    tabindex="0"
    role="region"
    aria-label="Чат с ИИ"
    onscroll={() => (atEnd = viewport.scrollHeight - viewport.scrollTop - viewport.clientHeight < 48)}
  >
    <div class="content" class:blank={!messages.length} bind:this={content}>
      {#each messages as m (m.id)}
        <MessageView message={m} {model} {actions} {onform} canRetry={m === last && run === 'idle'} />
      {:else}
        {@render empty()}
      {/each}
      {#if long && run === 'idle'}
        <p class="long">
          Чат стал длинным: модель может забыть его начало.
          <button type="button" onclick={actions.onnewchat}>Начать новый</button>
        </p>
      {/if}
    </div>
  </div>
  {#if !atEnd}
    <button type="button" class="to-end" aria-label="К последнему сообщению" onclick={scrollToEnd}
      ><Icon name="down" size={14} /></button
    >
  {/if}
  <div class="sr-only" role="status">{spoken}</div>
</div>

<style>
  .wrap {
    position: relative;
    flex: 1;
    min-height: 0;
  }

  .viewport {
    height: 100%;
    overflow-y: auto;
    overscroll-behavior: contain;
  }

  .viewport:focus-visible {
    outline: 2px solid var(--focus-ring);
    outline-offset: -2px;
  }

  .content {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    align-content: start;
    gap: var(--space-5);
    padding: var(--space-3) var(--space-4) var(--space-5);
  }

  .blank {
    min-height: 100%;
    align-content: end;
  }

  .long {
    margin: 0;
    padding-top: var(--space-3);
    border-top: 1px solid var(--border);
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  .long button {
    padding: 0;
    border: 0;
    border-radius: var(--radius-xs);
    background: none;
    color: var(--accent-text);
  }

  .to-end {
    position: absolute;
    bottom: var(--space-3);
    left: 50%;
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    padding: 0;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-full);
    background: var(--surface-overlay);
    box-shadow: var(--shadow);
    color: var(--text);
    transform: translateX(-50%);
    animation: appear var(--duration-fast) var(--ease);
  }

  @keyframes appear {
    from {
      opacity: 0;
    }
  }
</style>
