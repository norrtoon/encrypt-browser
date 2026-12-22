<script lang="ts">
  /* Шапка: выбор модели, история, новый чат, закрыть. */
  import Icon from './Icon.svelte'
  import { isLocal, sourceName } from './models'
  import { popover } from './popover'
  import type { AiActions, ChatSummary, ModelInfo } from './types'

  let {
    models,
    modelId,
    chats,
    chatId,
    actions,
    onmodelform,
  }: {
    models: ModelInfo[]
    modelId: string | null
    chats: ChatSummary[]
    chatId: string | null
    actions: AiActions
    /** null — новая модель. */
    onmodelform: (model: ModelInfo | null) => void
  } = $props()

  let open = $state<'models' | 'history' | null>(null)
  let modelBtn = $state<HTMLElement>()
  let historyBtn = $state<HTMLElement>()
  const close = () => (open = null)
  const toggle = (what: 'models' | 'history') => (open = open === what ? null : what)

  const model = $derived(models.find((m) => m.id === modelId) ?? null)
  /** Модели по источникам, в порядке появления. */
  const groups = $derived.by(() => {
    const map = new Map<string, ModelInfo[]>()
    for (const m of models) map.set(sourceName(m), [...(map.get(sourceName(m)) ?? []), m])
    return [...map]
  })

  function pick(id: string) {
    actions.onselectmodel(id)
    modelBtn?.focus()
    close()
  }
</script>

<header>
  {#if model}
    <button
      type="button"
      class="model"
      bind:this={modelBtn}
      aria-haspopup="dialog"
      aria-expanded={open === 'models'}
      aria-label="Модель: {model.name}, {sourceName(model)}"
      onclick={() => toggle('models')}
    >
      <span class="spark"><Icon name="sparkle" size={14} /></span>
      <span class="name">{model.name}</span>
      <span class="chevron"><Icon name="chevron" size={12} /></span>
    </button>
  {:else}
    <span class="model"><span class="spark"><Icon name="sparkle" size={14} /></span><span class="name">ИИ</span></span>
  {/if}

  <div class="tools">
    {#if model}
      <button
        type="button"
        class="icon-btn"
        bind:this={historyBtn}
        aria-label="История чатов"
        title="История чатов"
        aria-haspopup="dialog"
        aria-expanded={open === 'history'}
        onclick={() => toggle('history')}><Icon name="history" /></button
      >
      <button type="button" class="icon-btn" aria-label="Новый чат" title="Новый чат" onclick={actions.onnewchat}
        ><Icon name="plus" /></button
      >
    {/if}
    <button type="button" class="icon-btn" aria-label="Закрыть панель" title="Закрыть панель" onclick={actions.onclose}
      ><Icon name="close" /></button
    >
  </div>

  {#if open === 'models'}
    <div class="popover" role="dialog" aria-label="Выбор модели" use:popover={{ trigger: modelBtn, onclose: close }}>
      <div class="scroll">
        {#each groups as [source, list] (source)}
          <section>
            <h3>{source}{#if isLocal(list[0])}<span class="badge">на этом Mac</span>{/if}</h3>
            {#each list as m (m.id)}
              <div class="row">
                <button
                  type="button"
                  class="item"
                  data-item
                  aria-current={m.id === modelId}
                  onclick={() => pick(m.id)}
                >
                  <span class="title">{m.name}</span>
                  {#if m.id === modelId}<Icon name="check" size={14} />{/if}
                </button>
                <button
                  type="button"
                  class="icon-btn"
                  aria-label="Настроить {m.name}"
                  title="Настроить"
                  onclick={() => {
                    close()
                    onmodelform(m)
                  }}><Icon name="edit" size={14} /></button
                >
              </div>
            {/each}
          </section>
        {/each}
      </div>
      <button
        type="button"
        class="item add"
        data-item
        onclick={() => {
          close()
          onmodelform(null)
        }}><Icon name="plus" size={14} />Подключить модель</button
      >
    </div>
  {:else if open === 'history'}
    <div class="popover" role="dialog" aria-label="История чатов" use:popover={{ trigger: historyBtn, onclose: close }}>
      <div class="scroll">
        {#each chats as c (c.id)}
          <div class="row">
            <button
              type="button"
              class="item"
              data-item
              aria-current={c.id === chatId}
              onclick={() => {
                actions.onopenchat(c.id)
                close()
              }}
            >
              <span class="title">{c.title}</span>
              <span class="date">{c.date}</span>
            </button>
            <button
              type="button"
              class="icon-btn"
              aria-label="Удалить чат «{c.title}»"
              title="Удалить"
              onclick={() => actions.ondeletechat(c.id)}><Icon name="trash" size={14} /></button
            >
          </div>
        {:else}
          <p class="empty">Здесь появятся ваши чаты</p>
        {/each}
      </div>
    </div>
  {/if}
</header>

<style>
  header {
    position: relative;
    z-index: 2;
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    height: 48px;
    padding: 0 var(--space-2) 0 var(--space-3);
  }

  .model {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    min-width: 0;
    height: 32px;
    padding: 0 var(--space-2);
    border: 0;
    border-radius: var(--radius);
    background: transparent;
    color: var(--text);
    font-weight: var(--weight-semibold);
  }

  button.model:hover,
  button.model[aria-expanded='true'] {
    background: var(--fill-hover);
  }

  .spark {
    color: var(--ai-text);
  }

  .chevron {
    color: var(--text-muted);
  }

  .name,
  .title {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .tools {
    display: flex;
    flex: none;
    gap: 2px;
  }

  .popover {
    position: absolute;
    top: 44px;
    right: var(--space-3);
    left: var(--space-3);
    overflow: hidden;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-lg);
    background: var(--surface-overlay);
    box-shadow: var(--shadow-lg);
    transform-origin: top;
    animation: pop-in var(--duration-fast) var(--ease);
  }

  .scroll {
    max-height: min(420px, 60vh);
    padding: var(--space-2);
    overflow-y: auto;
  }

  section + section {
    margin-top: var(--space-2);
  }

  h3 {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    margin: 0;
    padding: var(--space-1) var(--space-2);
    color: var(--text-muted);
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
  }

  .badge {
    padding: 0 6px;
    border-radius: var(--radius-full);
    background: var(--success-soft);
    color: var(--success-text);
    font-size: var(--text-xs);
  }

  .row {
    display: flex;
    align-items: center;
    gap: 2px;
  }

  .item {
    display: flex;
    flex: 1;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    min-width: 0;
    min-height: 32px;
    padding: 0 var(--space-2);
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--text);
    text-align: left;
  }

  .item:hover {
    background: var(--fill-hover);
  }

  .item[aria-current='true'] {
    background: var(--ai-soft);
    color: var(--ai-text);
  }

  .item.add {
    justify-content: flex-start;
    gap: var(--space-2);
    width: calc(100% - var(--space-4));
    margin: var(--space-2);
  }

  .scroll + .add {
    position: relative;
  }

  .scroll + .add::before {
    content: '';
    position: absolute;
    top: calc(var(--space-2) * -1);
    right: calc(var(--space-2) * -1);
    left: calc(var(--space-2) * -1);
    border-top: 1px solid var(--border);
  }

  .date {
    flex: none;
    color: var(--text-muted);
    font-size: var(--text-sm);
  }

  .empty {
    margin: var(--space-4);
    color: var(--text-muted);
    text-align: center;
  }

  @keyframes pop-in {
    from {
      opacity: 0;
      transform: translateY(-4px) scale(0.98);
    }
  }
</style>
