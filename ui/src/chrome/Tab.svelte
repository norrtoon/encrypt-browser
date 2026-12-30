<script lang="ts">
  import Favicon from './Favicon.svelte'
  import Icon from './Icon.svelte'
  import type { TabData } from './types'
  import { displayTitle } from './url'

  let {
    tab,
    active,
    variant = 'strip',
    focusable = false,
    hover = false,
    onselect,
    onclose,
    ontogglemute,
    onmenu,
    onkeydown,
  }: {
    tab: TabData
    active: boolean
    /** strip — вкладка в горизонтальной полосе, row — строка боковой панели, pinned — закреплённая плитка. */
    variant?: 'strip' | 'row' | 'pinned'
    /** Вкладка в обходе Tab-клавишей (roving tabindex: только одна на список). */
    focusable?: boolean
    /** Принудительное состояние наведения — только для витрины состояний в превью. */
    hover?: boolean
    onselect?: (id: string) => void
    onclose?: (id: string, e: MouseEvent | KeyboardEvent) => void
    ontogglemute?: (id: string) => void
    onmenu?: (id: string, x: number, y: number) => void
    onkeydown?: (e: KeyboardEvent, id: string) => void
  } = $props()

  const title = $derived(displayTitle(tab.title, tab.url))
  const status = $derived(
    [tab.loading && 'загружается', tab.aiControlled && 'управляет ИИ', tab.capturing && 'использует камеру или микрофон', tab.muted ? 'звук выключен' : tab.audible && 'играет звук']
      .filter(Boolean)
      .join(', '),
  )
</script>

<div
  class="tab {variant}"
  class:active
  class:ai={tab.aiControlled}
  class:hover
  role="tab"
  id="tab-{tab.id}"
  aria-selected={active}
  aria-label={status ? `${title} (${status})` : title}
  tabindex={focusable ? 0 : -1}
  data-sort-id={tab.id}
  data-flip-id={tab.id}
  title={variant === 'pinned' ? title : undefined}
  onclick={() => onselect?.(tab.id)}
  onauxclick={(e) => e.button === 1 && onclose?.(tab.id, e)}
  oncontextmenu={(e) => {
    if (!onmenu) return
    e.preventDefault()
    onmenu(tab.id, e.clientX, e.clientY)
  }}
  onkeydown={(e) => onkeydown?.(e, tab.id)}
>
  <Favicon url={tab.url} icon={tab.favicon} color={tab.siteColor} loading={tab.loading} />

  {#if variant !== 'pinned'}
    <span class="title">{title}</span>
  {/if}

  {#if tab.pane && variant !== 'pinned'}
    <span class="pane" title={tab.pane === 1 ? 'Слева' : 'Справа'} aria-hidden="true">
      <svg width="14" height="12" viewBox="0 0 14 12" fill="none">
        <rect x=".5" y="1" width="13" height="10" rx="2" stroke="currentColor" />
        <rect x={tab.pane === 1 ? 2 : 7.5} y="2.5" width="4.5" height="7" rx=".8" fill="currentColor" />
      </svg>
    </span>
  {/if}

  {#if tab.aiControlled}
    <span class="ai-mark" aria-hidden="true"><Icon name="sparkle" size={12} /></span>
  {/if}

  {#if tab.capturing}
    <span class="capture" aria-hidden="true"></span>
  {/if}

  {#if (tab.audible || tab.muted) && variant !== 'pinned'}
    <button
      type="button"
      class="mini audio"
      class:muted={tab.muted}
      tabindex="-1"
      aria-label={tab.muted ? 'Включить звук вкладки' : 'Выключить звук вкладки'}
      title={tab.muted ? 'Включить звук' : 'Выключить звук'}
      onclick={(e) => {
        e.stopPropagation()
        ontogglemute?.(tab.id)
      }}
    >
      <Icon name={tab.muted ? 'speakerMuted' : 'speaker'} size={14} />
    </button>
  {/if}

  {#if variant !== 'pinned'}
    <button
      type="button"
      class="mini close"
      tabindex="-1"
      aria-label="Закрыть вкладку «{title}»"
      title="Закрыть вкладку"
      onclick={(e) => {
        e.stopPropagation()
        onclose?.(tab.id, e)
      }}
    >
      <Icon name="close" size={12} />
    </button>
  {/if}
</div>

<style>
  .tab {
    position: relative;
    isolation: isolate;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    min-width: 0;
    height: 30px;
    padding: 0 var(--space-1) 0 var(--space-2);
    border-radius: var(--radius);
    color: var(--text-secondary);
    font-size: var(--text-sm);
    cursor: default;
    user-select: none;
    -webkit-user-select: none;
    animation: tab-in var(--duration) var(--ease);
  }

  /* Фон наведения и активной вкладки — отдельные слои, переключаются через opacity. */
  .tab::before,
  .tab::after {
    content: '';
    position: absolute;
    inset: 0;
    z-index: -1;
    border-radius: inherit;
    opacity: 0;
    transition: opacity var(--duration-fast) var(--ease);
    pointer-events: none;
  }

  .tab::before {
    background: var(--fill-hover);
  }

  .tab::after {
    background: var(--surface-raised);
    box-shadow:
      inset 0 0 0 1px var(--border),
      var(--shadow-sm);
  }

  .tab:hover::before,
  .tab.hover::before {
    opacity: 1;
  }

  .tab.active {
    color: var(--text);
  }

  .tab.active::after {
    opacity: 1;
  }

  .tab.active::before {
    opacity: 0;
  }

  .tab:focus-visible {
    outline: 2px solid var(--focus-ring);
    outline-offset: -2px;
  }

  /* ИИ управляет вкладкой: рамка и свечение цвета ИИ. */
  .tab.ai::after {
    opacity: 1;
    background: var(--ai-soft);
    box-shadow:
      inset 0 0 0 1px var(--ai-border),
      var(--ai-glow);
  }

  .tab.ai.active::after {
    background: var(--surface-raised);
  }

  .pane { display: flex; color: var(--accent-text); }

  .ai-mark {
    flex: none;
    color: var(--ai-text);
  }

  .capture {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: var(--radius-full);
    background: var(--danger);
  }

  .pinned .capture {
    position: absolute;
    top: 4px;
    right: 5px;
  }

  .title {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    /* Длинный заголовок гаснет у края вместо многоточия. */
    mask-image: linear-gradient(to right, black calc(100% - 18px), transparent);
  }

  .mini {
    position: relative;
    display: grid;
    place-items: center;
    flex: none;
    width: 20px;
    height: 20px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-xs);
    background: transparent;
    color: var(--text-secondary);
  }

  .mini::before {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: inherit;
    background: var(--fill-active);
    opacity: 0;
    transition: opacity var(--duration-fast) var(--ease);
  }

  .mini:hover::before {
    opacity: 1;
  }

  .mini :global(svg) {
    position: relative;
  }

  .audio.muted {
    color: var(--text-muted);
  }

  /* Кнопка закрытия видна на активной вкладке и при наведении. */
  .close {
    opacity: 0;
    transition: opacity var(--duration-fast) var(--ease);
  }

  .tab:hover .close,
  .tab.hover .close,
  .tab.active .close,
  .tab:focus-visible .close {
    opacity: 1;
  }

  /* Строка боковой панели */
  .row {
    height: 32px;
    padding-left: var(--space-3);
    font-size: var(--text-base);
  }

  /* Закреплённая плитка: только значок */
  .pinned {
    justify-content: center;
    padding: 0;
  }

  .pinned .ai-mark {
    position: absolute;
    top: 2px;
    right: 3px;
  }

  @keyframes tab-in {
    from {
      opacity: 0;
      transform: scale(0.94);
    }
  }
</style>
