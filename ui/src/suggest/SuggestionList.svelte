<script lang="ts">
  /*
   * Список подсказок под адресной строкой. Клавиши остаются в поле: выбранную строку сообщает
   * владелец. Нажатие срабатывает на mousedown без потери фокуса у поля.
   */
  import Favicon from '../chrome/Favicon.svelte'
  import Icon from '../chrome/Icon.svelte'
  import { displayTitle, urlParts } from '../chrome/url'
  import { listHeight, mark, MAX_ROWS, ROW_HEIGHT, type Suggestion } from './suggest'

  let {
    items,
    query,
    selected,
    engine,
    onpick,
  }: {
    items: readonly Suggestion[]
    query: string
    /** Номер строки, выбранной стрелками; -1 — ни одной. */
    selected: number
    /** Поисковик, который ответит на строки `search`. */
    engine: string
    onpick: (item: Suggestion, options: { newTab: boolean }) => void
  } = $props()

  const address = (url: string) => {
    const p = urlParts(url)
    return p ? p.host + p.rest : url
  }
</script>

{#snippet marked(text: string)}{#each mark(text, query) as piece, i (i)}{#if piece.hit}<b>{piece.text}</b
      >{:else}{piece.text}{/if}{/each}{/snippet}

{#if items.length}
  <ul role="listbox" aria-label="Подсказки" style:height="{listHeight(items.length)}px">
    {#each items.slice(0, MAX_ROWS) as item, i (item.id)}
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <li
        role="option"
        aria-selected={i === selected}
        style:height="{ROW_HEIGHT}px"
        onmousedown={(e) => {
          e.preventDefault()
          if (e.button < 2) onpick(item, { newTab: e.metaKey || e.button === 1 })
        }}
      >
        {#if item.kind === 'search'}
          <span class="icon"><Icon name="search" /></span>
          <span class="title">{@render marked(item.title)}</span>
          <span class="kind">Искать в {engine}</span>
        {:else}
          <Favicon url={item.url} icon={item.favicon} color={null} />
          <span class="title">{@render marked(displayTitle(item.title, item.url))}</span>
          <span class="url">{@render marked(address(item.url))}</span>
          {#if item.kind === 'tab'}
            <span class="kind tab"><Icon name="tabs" size={14} />Перейти на вкладку</span>
          {:else if item.kind === 'bookmark'}
            <span class="kind star" title="Закладка"><Icon name="star" size={14} filled /></span>
          {/if}
        {/if}
      </li>
    {/each}
  </ul>
{/if}

<style>
  ul {
    container: suggest / inline-size;
    margin: 0;
    padding: var(--space-1);
    overflow: hidden;
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--surface-overlay);
    box-shadow: var(--shadow-lg);
    color: var(--text);
    list-style: none;
    cursor: default;
    user-select: none;
    -webkit-user-select: none;
  }

  li {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: 0 var(--space-3) 0 var(--space-2);
    border-radius: var(--radius);
    white-space: nowrap;
  }

  li:hover {
    background: var(--fill-hover);
  }

  li[aria-selected='true'] {
    background: var(--accent-soft);
  }

  .icon {
    flex: none;
    color: var(--text-muted);
  }

  /* Заголовки страниц недоверенные: свой порядок письма не выходит за строку. */
  .title,
  .url {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    unicode-bidi: isolate;
  }

  .title {
    flex: 0 1 auto;
  }

  .url {
    flex: 1 1.5 30%;
    color: var(--text-muted);
    font-size: var(--text-sm);
  }

  b {
    font-weight: var(--weight-semibold);
  }

  .url b,
  li[aria-selected='true'] .url {
    color: var(--text-secondary);
  }

  .kind {
    display: flex;
    flex: none;
    align-items: center;
    gap: var(--space-1);
    margin-left: auto;
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  .tab {
    color: var(--accent-text);
  }

  .star {
    color: var(--text-muted);
  }

  @container suggest (max-width: 480px) {
    .url {
      display: none;
    }

    .title {
      flex: 1;
    }
  }
</style>
