<script lang="ts">
  /* Поле запроса: Enter отправляет, Shift+Enter переносит строку, Esc останавливает ИИ. */
  import Icon from './Icon.svelte'
  import type { RunState, TabContext } from './types'

  let {
    text = $bindable(''),
    run,
    context,
    local,
    source,
    onsend,
    onstop,
    oncontext,
  }: {
    text?: string
    run: RunState
    context: TabContext | null
    /** Модель работает на этом Mac. */
    local: boolean
    source: string
    onsend: (text: string) => void
    onstop: () => void
    oncontext: (enabled: boolean) => void
  } = $props()

  let input: HTMLTextAreaElement
  export function focus() {
    input.focus()
  }

  const ready = $derived(run === 'idle' && text.trim() !== '')
  const where = $derived(
    local
      ? 'ИИ прочитает страницу, когда вы зададите вопрос. Её текст не покидает этот Mac'
      : `Текст страницы уйдёт в ${source} только вместе с вашим вопросом`,
  )

  function send() {
    if (!ready) return
    onsend(text.trim())
    text = ''
  }

  function key(e: KeyboardEvent) {
    if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) {
      e.preventDefault()
      if (!e.repeat) send()
    } else if (e.key === 'Escape' && run !== 'idle') {
      e.preventDefault()
      onstop()
    }
  }
</script>

<form
  onsubmit={(e) => {
    e.preventDefault()
    send()
  }}
>
  <textarea
    bind:this={input}
    bind:value={text}
    rows="1"
    aria-label="Запрос к ИИ"
    placeholder={context?.enabled ? 'Спросите о странице или поручите действие' : 'Спросите о чём угодно'}
    onkeydown={key}
  ></textarea>
  <div class="row">
    {#if context}
      <button
        type="button"
        class="context"
        class:on={context.enabled}
        aria-pressed={context.enabled}
        aria-label="ИИ видит вкладку: {context.title}"
        title={context.enabled ? `${context.title}\n${where}. Нажмите, чтобы скрыть` : 'Показать вкладку ИИ'}
        onclick={() => oncontext(!context.enabled)}
      >
        <Icon name={context.enabled ? 'eye' : 'eyeOff'} size={14} />
        <span>{context.enabled ? `Видит вкладку: ${context.title}` : 'Не видит вкладку'}</span>
      </button>
    {/if}
    {#if run === 'answering'}
      <button type="button" class="send" aria-label="Остановить ответ" title="Остановить (Esc)" onclick={onstop}
        ><Icon name="stop" size={14} /></button
      >
    {:else}
      <button type="submit" class="send" aria-label="Отправить" title="Отправить (Enter)" disabled={!ready}
        ><Icon name="up" size={14} /></button
      >
    {/if}
  </div>
</form>

<style>
  form {
    flex: none;
    margin: 0 var(--space-3) var(--space-3);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-lg);
    background: var(--surface-raised);
  }

  form:has(textarea:focus-visible) {
    outline: 2px solid var(--focus-ring);
    outline-offset: -1px;
  }

  textarea {
    display: block;
    width: 100%;
    min-height: 40px;
    max-height: 180px;
    padding: var(--space-3) var(--space-3) var(--space-1);
    border: 0;
    outline: 0;
    background: transparent;
    color: var(--text);
    font: inherit;
    line-height: var(--leading);
    field-sizing: content;
    resize: none;
  }

  textarea::placeholder {
    color: var(--text-muted);
  }

  .row {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-2);
  }

  .context {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    height: 26px;
    padding: 0 var(--space-2);
    border: 0;
    border-radius: var(--radius-full);
    background: transparent;
    color: var(--text-muted);
    font-size: var(--text-sm);
  }

  .context:hover {
    background: var(--fill-hover);
  }

  .context.on {
    background: var(--ai-soft);
    color: var(--ai-text);
  }

  .context.on:hover {
    background: var(--ai-soft-hover);
  }

  .context span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .send {
    display: grid;
    flex: none;
    place-items: center;
    width: 28px;
    height: 28px;
    margin-left: auto;
    padding: 0;
    border: 0;
    border-radius: var(--radius-full);
    background: var(--ai);
    color: var(--on-ai);
  }

  .send:hover {
    background: var(--ai-hover);
  }

  .send:disabled {
    background: var(--fill-active);
    color: var(--text-muted);
    opacity: 1;
  }
</style>
