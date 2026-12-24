<script lang="ts">
  /* История по дням. Enter открывает, Delete удаляет запись, остальное в меню «…» и по правой кнопке. */
  import Favicon from '../chrome/Favicon.svelte'
  import Icon from '../chrome/Icon.svelte'
  import { displayTitle, urlParts } from '../chrome/url'
  import Dialog from '../settings/Dialog.svelte'
  import { dayStart, dayTitle, safeHref, timeOf } from '../text'
  import ClearHistoryDialog from './ClearHistoryDialog.svelte'
  import Menu from './Menu.svelte'
  import type { HistoryActions, HistoryData, HistoryEntry } from './types'
  import VirtualList from './VirtualList.svelte'

  let {
    data,
    searching,
    now,
    clock,
    actions,
  }: { data: HistoryData; searching: boolean; now: number; clock: () => number; actions: HistoryActions } = $props()

  type Item = { day: string; key: string } | { entry: HistoryEntry }

  const items = $derived.by(() => {
    const out: Item[] = []
    // Записи идут от новых к старым: новый день начинается, когда время ушло за полночь.
    let from = Infinity
    for (const entry of data.entries) {
      if (entry.at < from) {
        from = dayStart(entry.at)
        out.push({ day: dayTitle(entry.at, now), key: `d${from}` })
      }
      out.push({ entry })
    }
    return out
  })
  const keyOf = (item: Item) => ('day' in item ? item.key : item.entry.id)

  let list = $state<ReturnType<typeof VirtualList<Item>>>()
  let menu: ReturnType<typeof Menu>
  /** Когда открыли очистку: от этого времени считается «последний час». */
  let clearing = $state<number | null>(null)
  let site = $state<string | null>(null)

  async function remove(entry: HistoryEntry) {
    await list?.focusBeside(entry.id)
    actions.onremove(entry.id)
  }

  function showMenu(entry: HistoryEntry, at: HTMLElement | { x: number; y: number }) {
    void menu.open(`Действия: ${displayTitle(entry.title, entry.url)}`, [
      { label: 'Открыть в новой вкладке', run: () => actions.onopen(entry.url, { newTab: true }) },
      { label: 'Удалить запись', run: () => void remove(entry), divider: true },
      { label: `Удалить весь сайт ${entry.site}`, run: () => (site = entry.site), danger: true },
    ], at)
  }

  const open = (e: MouseEvent, entry: HistoryEntry) => {
    e.preventDefault()
    actions.onopen(entry.url, { newTab: e.metaKey || e.button === 1 })
  }
</script>

<div class="bar">
  <h2>История</h2>
  <button type="button" class="btn" onclick={() => (clearing = clock())}>Очистить…</button>
</div>

{#if data.failed}
  <p class="failed" role="alert">Удалить не получилось, записи остались. Проверьте, есть ли место на диске, и попробуйте ещё раз.</p>
{/if}

{#if items.length}
  <div class="list">
    <VirtualList
      bind:this={list}
      {items}
      label={searching ? 'Найдено в истории' : 'История'}
      key={keyOf}
      height={(item) => ('day' in item ? 44 : 40)}
      isHeader={(item) => 'day' in item}
      more={data.more}
      onmore={actions.onmore}
    >
      {#snippet row(item, tabindex)}
        {#if 'day' in item}
          <h3 class="day">{item.day}</h3>
        {:else}
          {@const entry = item.entry}
          {@const host = urlParts(entry.url)?.host ?? ''}
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <div
            class="row"
            oncontextmenu={(e) => {
              e.preventDefault()
              showMenu(entry, { x: e.clientX, y: e.clientY })
            }}
            onkeydown={(e) => {
              if (e.key !== 'Delete' && e.key !== 'Backspace') return
              e.preventDefault()
              void remove(entry)
            }}
          >
            <time datetime={new Date(entry.at).toISOString()}>{timeOf(entry.at)}</time>
            <Favicon url={entry.url} icon={entry.favicon} color={null} />
            <a
              class="main"
              data-main
              {tabindex}
              href={safeHref(entry.url)}
              title={entry.url}
              onclick={(e) => open(e, entry)}
              onauxclick={(e) => e.button === 1 && open(e, entry)}
            >
              <span class="title">{displayTitle(entry.title, entry.url)}</span>
              <span class="side">{host}</span>
            </a>
            <button
              type="button"
              class="more"
              {tabindex}
              aria-label="Действия: {displayTitle(entry.title, entry.url)}"
              aria-haspopup="menu"
              onclick={(e) => showMenu(entry, e.currentTarget)}><Icon name="more" size={14} /></button
            >
          </div>
        {/if}
      {/snippet}
    </VirtualList>
  </div>
{:else}
  <div class="blank">
    {#if searching}
      <h3>Ничего не нашлось</h3>
      <p>Поиск смотрит названия и адреса страниц. Попробуйте одно слово или начало адреса.</p>
    {:else}
      <h3>История пуста</h3>
      <p>Здесь появятся страницы, которые вы откроете.</p>
    {/if}
  </div>
{/if}

<Menu bind:this={menu} />

{#if clearing !== null}
  <ClearHistoryDialog
    now={clearing}
    oncount={actions.oncount}
    onclear={actions.onremoverange}
    onclose={() => (clearing = null)}
  />
{/if}
{#if site}
  {@const target = site}
  <Dialog title="Удалить сайт из истории?" onclose={() => (site = null)}>
    <p class="note">Из истории пропадут все страницы {target}: с www и без, на любом порту. Вернуть их нельзя. Другие
      поддомены и вход на сайт останутся.</p>
    <div class="actions">
      <button type="button" class="btn" onclick={() => (site = null)}>Отмена</button>
      <button
        type="button"
        class="btn danger"
        onclick={() => {
          actions.onremovesite(target)
          site = null
        }}>Удалить</button
      >
    </div>
  </Dialog>
{/if}

<style>
  .day {
    display: flex;
    align-items: end;
    height: 44px;
    margin: 0;
    padding: 0 var(--space-3) var(--space-2);
    font-size: var(--text-base);
    font-weight: var(--weight-semibold);
  }

  time {
    flex: none;
    width: 38px;
    color: var(--text-muted);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
  }

  .failed {
    margin: 0 0 var(--space-3);
    color: var(--danger-text);
    text-wrap: pretty;
  }

  .note {
    margin: 0;
    color: var(--text-secondary);
    overflow-wrap: anywhere;
  }
</style>
