<script lang="ts">
  import AddressBar from './AddressBar.svelte'
  import BlockerBadge from './BlockerBadge.svelte'
  import IconButton from './IconButton.svelte'
  import type { Suggestions } from '../suggest/suggestions.svelte'
  import type { NavSlots, TabData } from './types'

  let {
    tab,
    pair = [],
    onselect,
    privateWindow = false,
    onback,
    onforward,
    onreload,
    onstop,
    onnavigate,
    onbookmark,
    onblocker,
    suggestions,
    prompt,
    find,
    marks,
    tools,
    prepareBookmark,
    navigatePane,
    comparePages,
    swapPanes,
  }: NavSlots & {
    tab: TabData | null
    pair?: TabData[]
    onselect?: (id: string, options: { keepFocus: boolean }) => void
    privateWindow?: boolean
    onback: () => void
    onforward: () => void
    onreload: () => void
    onstop: () => void
    onnavigate: (input: string) => void
    onbookmark?: (tabId?: string) => void
    onblocker?: () => void
    suggestions?: Suggestions
  } = $props()

  /** Пользователь печатает адрес: запрос разрешения уступает место и потом вернётся. */
  let typing = $state(false)

  const fields: Record<string, ReturnType<typeof AddressBar> | undefined> = {}
  const panes = $derived(pair.length === 2 ? pair : [tab])
  function select(pane: TabData | null, keepFocus = true) {
    if (pane && tab?.id !== pane.id) onselect?.(pane.id, { keepFocus })
  }

  /** Фокус в адресную строку по просьбе ядра (новая вкладка, Cmd+L). */
  export function focusAddress(select = false) {
    fields[tab?.id ?? '']?.focus(select)
  }

  /** Введённый адрес не поддерживается. */
  export function rejectAddress() {
    fields[tab?.id ?? '']?.reject()
  }
</script>

<div class="nav" class:paired={panes.length === 2} class:finding={find} class:asking={prompt}>
  <div class="side left">
    <IconButton icon="back" label="Назад" disabled={!tab?.canGoBack} onclick={onback} />
    <IconButton icon="forward" label="Вперёд" disabled={!tab?.canGoForward} onclick={onforward} />
    {#if tab?.loading}
      <IconButton icon="close" label="Остановить загрузку" onclick={onstop} />
    {:else}
      <IconButton icon="reload" label="Обновить" disabled={!tab?.url} onclick={onreload} />
    {/if}
    {#if panes.length === 2}{@render comparePages?.()}{/if}
  </div>

  {#each panes as pane, i (pane?.id ?? '')}
    {#if i === 1}{@render swapPanes?.()}{/if}
    <div
      class="address-wrap" class:current={pane?.id === tab?.id}
      onfocusin={(e) => (typing = e.target instanceof HTMLInputElement)}
      onfocusout={() => (typing = false)}
    >
      {#if prompt && !typing && pane?.id === tab?.id}<div class="prompt">{@render prompt()}</div>{/if}
      <AddressBar bind:this={fields[pane?.id ?? '']}
        onedit={() => select(pane)}
        label={panes.length === 1 ? 'Адресная строка' : i === 0 ? 'Адрес слева' : 'Адрес справа'}
        url={pane?.url ?? ''}
        {suggestions}
        onnavigate={url => pane?.pane && navigatePane ? navigatePane(pane.id, url) : onnavigate(url)}
      >
        {#snippet trailing()}
          {@render marks?.(pane?.id ?? '')}
          <span class="extras">
            {#if pane?.url && onblocker}
              <BlockerBadge count={pane.blocked} onclick={onblocker} />
            {/if}
            {#if pane?.url && onbookmark && /^https?:\/\//i.test(pane.url)}
              <IconButton
                onpointerenter={prepareBookmark}
                icon="star"
                size={24}
                tone="accent"
                label={pane.bookmarked
                  ? 'Изменить закладку'
                  : privateWindow
                    ? 'Добавить в закладки. Закладка останется и после закрытия окна'
                    : 'Добавить в закладки'}
                pressed={pane.bookmarked}
                onclick={() => { select(pane, false); onbookmark?.(pane.id) }}
              />
            {/if}
          </span>
        {/snippet}
      </AddressBar>
    </div>
  {/each}
  {#if find}<div class="find">{@render find()}</div>{/if}
  <div class="side right">{@render tools?.()}</div>
</div>

<style>
  .nav {
    display: flex;
    align-items: center;
    gap: 2px;
    height: 40px;
    padding: 0 var(--space-2) 0 var(--space-2);
  }

  .address-wrap {
    position: relative;
    flex: 1;
    min-width: 0;
    margin: 0 var(--space-1) 0 var(--space-2);
  }

  .side { display: contents; }
  .paired .side {
    display: flex;
    align-items: center;
    gap: 2px;
    width: 184px;
    flex: none;
  }
  .paired .right { justify-content: flex-end; }
  @container chrome (max-width: 940px) {
    .paired .side { width: 118px; }
  }
  @container chrome (max-width: 660px) {
    .paired .side { width: 90px; }
    .paired .left > :global(:nth-child(2)) { display: none; }
  }

  .paired .address-wrap {
    margin-inline: 3px;
  }

  .paired .address-wrap :global(.address) {
    background: var(--surface-raised);
    box-shadow: inset 0 0 0 1px var(--border);
  }

  .paired .current :global(.address) {
    box-shadow: inset 0 0 0 1.5px var(--accent);
  }

  .extras {
    display: contents;
  }

  /* Во время поиска видно, на каком сайте ищут: сначала сжимается поле поиска. */
  .finding .address-wrap {
    min-width: 230px;
  }

  .find {
    flex: 0 1 340px;
    min-width: 224px;
    margin-right: var(--space-1);
  }

  /* Поверх адреса, того же размера: полоса не меняет высоту. */
  .prompt {
    position: absolute;
    inset: 0;
    z-index: 2;
    border-radius: var(--radius);
    background: var(--surface);
  }

  /* В узком окне запрос занимает всю строку: домен важнее кнопок навигации. */
  .paired.asking {
    position: relative;
  }

  .paired.asking .address-wrap {
    position: static;
  }

  .paired.asking .prompt {
    inset: 5px 8px;
  }

  @container chrome (max-width: 720px) {
    .nav {
      position: relative;
    }

    .address-wrap {
      position: static;
    }

    .prompt {
      inset: 5px var(--space-2);
    }

    /* Запрос закрыл бы поле поиска: оно ждёт ответа, ввод вслепую не идёт. */
    .asking .find {
      visibility: hidden;
    }
  }

  /* Совсем узко: на время поиска кнопки уступают место, домен остаётся. */
  @container chrome (max-width: 640px) {
    .finding > :global(:not(.address-wrap, .find)),
    .finding .extras {
      display: none;
    }

    .finding .address-wrap {
      min-width: 152px;
      margin-left: 0;
    }
  }
</style>
