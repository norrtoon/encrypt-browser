<script lang="ts">
  /* Сетка частых сайтов: до 8 плиток, добавить / изменить / удалить. */
  import { tick } from 'svelte'
  import Icon from '../chrome/Icon.svelte'
  import { dismiss } from './dismiss'
  import SiteDialog from './SiteDialog.svelte'
  import { DEFAULT_SITES, gridColumns, hostOf, inkOn, isDefaultSites, letterOf, MAX_SITES, newSiteId, tileColor, type Site } from './sites'

  let { sites, onchange }: { sites: Site[]; onchange: (sites: Site[]) => void } = $props()

  let menuFor = $state<string | null>(null)
  let editing = $state<{ site: Site | null } | null>(null)
  /** Набор до возврата к начальному: пока страница открыта, его можно вернуть. */
  let replaced = $state.raw<Site[] | null>(null)
  let undoButton = $state<HTMLButtonElement>()

  function change(next: Site[]) {
    replaced = null
    onchange(next)
  }

  function remove(id: string) {
    menuFor = null
    change(sites.filter((s) => s.id !== id))
  }

  function save(title: string, url: string) {
    const target = editing?.site
    if (target) {
      // Сменился адрес — цвет плитки рассчитаем заново.
      const color = url === target.url ? target.color : null
      change(sites.map((s) => (s.id === target.id ? { ...s, title, url, color } : s)))
    } else {
      change([...sites, { id: newSiteId(), title, url, color: null }].slice(0, MAX_SITES))
    }
  }

  function restoreDefaults() {
    menuFor = null
    const before = sites
    change(DEFAULT_SITES.map((s) => ({ ...s })))
    if (before.length === 0) return
    replaced = before
    // Кнопка меню исчезла вместе с плиткой: фокус уходит на «Отменить».
    void tick().then(() => undoButton?.focus())
  }
</script>

<section class="sites" aria-label="Частые сайты">
  {#if sites.length === 0}
    <div class="empty">
      <p>Здесь будут ваши сайты</p>
      <div class="empty-actions">
        <button type="button" class="link" onclick={() => (editing = { site: null })}>Добавить сайт</button>
        <span aria-hidden="true">·</span>
        <button type="button" class="link" onclick={restoreDefaults}>Вернуть начальный набор</button>
      </div>
    </div>
  {:else}
    <ul class="grid" style:--cols={gridColumns(sites.length + (sites.length < MAX_SITES ? 1 : 0))}>
      {#each sites as site (site.id)}
        {@const color = tileColor(site)}
        <li class="item" class:menu-open={menuFor === site.id}>
          <a class="tile" href={site.url} title="{site.title} — {hostOf(site.url)}">
            <span class="icon" style:--tile={color} style:--tile-ink={inkOn(color)} aria-hidden="true"
              >{letterOf(site)}</span
            >
            <span class="label">{site.title}</span>
          </a>
          <button
            type="button"
            class="more"
            aria-label="Действия: {site.title}"
            aria-haspopup="menu"
            aria-expanded={menuFor === site.id}
            onclick={() => (menuFor = menuFor === site.id ? null : site.id)}
          >
            <Icon name="more" size={14} />
          </button>
          {#if menuFor === site.id}
            <div class="menu" role="menu" aria-label="Действия: {site.title}" use:dismiss={() => (menuFor = null)}>
              <button
                type="button"
                role="menuitem"
                onclick={() => {
                  menuFor = null
                  editing = { site }
                }}>Изменить</button
              >
              <button type="button" role="menuitem" class="danger" onclick={() => remove(site.id)}>Удалить</button>
              {#if !isDefaultSites(sites)}
                <button type="button" role="menuitem" class="all" onclick={restoreDefaults}>Вернуть начальный набор</button>
              {/if}
            </div>
          {/if}
        </li>
      {/each}
      {#if sites.length < MAX_SITES}
        <li class="item">
          <button type="button" class="tile add" onclick={() => (editing = { site: null })}>
            <span class="icon" aria-hidden="true"><Icon name="plus" /></span>
            <span class="label">Добавить</span>
          </button>
        </li>
      {/if}
    </ul>
  {/if}
  <p class="restored" role="status">
    {#if replaced}
      Возвращён начальный набор сайтов.
      <button type="button" class="link" bind:this={undoButton} onclick={() => change(replaced!)}>Отменить</button>
    {/if}
  </p>
</section>

{#if editing}
  <SiteDialog
    heading={editing.site ? 'Изменить сайт' : 'Добавить сайт'}
    title={editing.site?.title}
    url={editing.site?.url}
    onsave={save}
    onclose={() => (editing = null)}
  />
{/if}

<style>
  .sites {
    position: relative;
    width: 100%;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(var(--cols), minmax(0, 112px));
    justify-content: center;
    gap: var(--space-2);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .item {
    position: relative;
  }

  .tile {
    position: relative;
    display: grid;
    justify-items: center;
    gap: var(--space-2);
    width: 100%;
    padding: var(--space-3) var(--space-1) var(--space-2);
    border: 0;
    border-radius: var(--radius-lg);
    background: transparent;
    color: var(--text-secondary);
    font: inherit;
    text-decoration: none;
  }

  /* Подложка наведения — отдельный слой с opacity. */
  .tile::before {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: inherit;
    background: var(--fill-hover);
    opacity: 0;
    transition: opacity var(--duration-fast) var(--ease);
  }

  .item:hover .tile::before,
  .menu-open .tile::before {
    opacity: 1;
  }

  .tile > * {
    position: relative;
  }

  .tile:focus-visible,
  .more:focus-visible,
  .menu button:focus-visible,
  .link:focus-visible {
    outline: 2px solid var(--focus-ring);
    outline-offset: 1px;
  }

  .icon {
    display: grid;
    place-items: center;
    width: 48px;
    height: 48px;
    border-radius: var(--radius-lg);
    background: var(--tile);
    color: var(--tile-ink);
    font-size: 20px;
    font-weight: var(--weight-semibold);
    box-shadow: var(--shadow-sm);
    transition: transform var(--duration-fast) var(--ease);
  }

  .item:hover .icon {
    transform: translateY(-2px);
  }

  .tile:active .icon {
    transform: scale(0.95);
  }

  .add .icon {
    border: 1px dashed var(--border-strong);
    background: transparent;
    color: var(--text-muted);
    box-shadow: none;
  }

  .label {
    max-width: 100%;
    overflow: hidden;
    font-size: var(--text-sm);
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .more {
    position: absolute;
    top: var(--space-1);
    right: var(--space-1);
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-full);
    background: var(--surface-overlay);
    color: var(--text-secondary);
    box-shadow: var(--shadow-sm);
    opacity: 0;
    transition: opacity var(--duration-fast) var(--ease);
  }

  .item:hover .more,
  .more:focus-visible,
  .menu-open .more {
    opacity: 1;
  }

  /* Без мыши (сенсор) кнопка действий видна всегда. */
  @media (hover: none) {
    .more {
      opacity: 1;
    }
  }

  .menu {
    position: absolute;
    top: 32px;
    right: 0;
    z-index: 10;
    display: grid;
    min-width: 140px;
    padding: var(--space-1);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface-overlay);
    box-shadow: var(--shadow-lg);
    transform-origin: top right;
    animation: pop-in var(--duration-fast) var(--ease);
  }

  .menu button {
    height: 30px;
    padding: 0 var(--space-2);
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--text);
    font: inherit;
    text-align: left;
  }

  .menu button:hover {
    background: var(--fill-hover);
  }

  .menu .danger {
    color: var(--danger-text);
  }

  /* Касается всего набора, а не одной плитки: отделено чертой. */
  .menu .all {
    position: relative;
    margin-top: 9px;
    white-space: nowrap;
  }

  .menu .all::before {
    content: '';
    position: absolute;
    top: -5px;
    right: 0;
    left: 0;
    border-top: 1px solid var(--border);
  }

  /* Вне потока: появление строки не сдвигает плитки. */
  .restored {
    position: absolute;
    top: calc(100% + var(--space-3));
    right: 0;
    left: 0;
    margin: 0;
    color: var(--text-secondary);
    text-align: center;
  }

  .empty {
    display: grid;
    justify-items: center;
    gap: var(--space-2);
    padding: var(--space-6) var(--space-4);
    border: 1px dashed var(--border-strong);
    border-radius: var(--radius-lg);
    color: var(--text-secondary);
    text-align: center;
  }

  .empty p {
    margin: 0;
  }

  .empty-actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: var(--space-2);
    color: var(--text-muted);
  }

  .link {
    padding: 0;
    border: 0;
    background: none;
    color: var(--accent-text);
    font: inherit;
  }

  .link:hover {
    text-decoration: underline;
  }

  @media (max-width: 420px) {
    .icon {
      width: 40px;
      height: 40px;
      font-size: 17px;
    }

    .grid {
      gap: var(--space-1);
    }
  }

  @keyframes pop-in {
    from {
      opacity: 0;
      transform: scale(0.96) translateY(-4px);
    }
  }
</style>
