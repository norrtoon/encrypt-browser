<script lang="ts">
  import AddressBar from './AddressBar.svelte'
  import BlockerBadge from './BlockerBadge.svelte'
  import IconButton from './IconButton.svelte'
  import type { Suggestions } from '../suggest/suggestions.svelte'
  import type { NavSlots, TabData } from './types'
  import { internalPage } from './url'

  let {
    tab,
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
  }: NavSlots & {
    tab: TabData | null
    privateWindow?: boolean
    onback: () => void
    onforward: () => void
    onreload: () => void
    onstop: () => void
    onnavigate: (input: string) => void
    onbookmark?: () => void
    onblocker?: () => void
    suggestions?: Suggestions
  } = $props()

  /** Пользователь печатает адрес: запрос разрешения уступает место и потом вернётся. */
  let typing = $state(false)

  let address: ReturnType<typeof AddressBar> | undefined = $state()

  /** Фокус в адресную строку по просьбе ядра (новая вкладка, Cmd+L). */
  export function focusAddress(select = false) {
    address?.focus(select)
  }

  /** Введённый адрес не поддерживается. */
  export function rejectAddress() {
    address?.reject()
  }
</script>

<div class="nav" class:finding={find} class:asking={prompt}>
  <IconButton icon="back" label="Назад" disabled={!tab?.canGoBack} onclick={onback} />
  <IconButton icon="forward" label="Вперёд" disabled={!tab?.canGoForward} onclick={onforward} />
  {#if tab?.loading}
    <IconButton icon="close" label="Остановить загрузку" onclick={onstop} />
  {:else}
    <IconButton icon="reload" label="Обновить" disabled={!tab?.url} onclick={onreload} />
  {/if}

  <div
    class="address-wrap"
    onfocusin={(e) => (typing = e.target instanceof HTMLInputElement)}
    onfocusout={() => (typing = false)}
  >
    {#if prompt && !typing}<div class="prompt">{@render prompt()}</div>{/if}
    {#key tab?.id}
      <AddressBar bind:this={address} url={tab?.url ?? ''} {suggestions} {onnavigate}>
        {#snippet trailing()}
          {@render marks?.()}
          <span class="extras">
            {#if tab?.url && onblocker}
              <BlockerBadge count={tab.blocked} onclick={onblocker} />
            {/if}
            {#if tab?.url && onbookmark && !internalPage(tab.url)}
              <IconButton
                icon="star"
                size={24}
                tone="accent"
                label={tab.bookmarked
                  ? 'Убрать из закладок'
                  : privateWindow
                    ? 'Добавить в закладки. Закладка останется и после закрытия окна'
                    : 'Добавить в закладки'}
                pressed={tab.bookmarked}
                onclick={onbookmark}
              />
            {/if}
          </span>
        {/snippet}
      </AddressBar>
    {/key}
  </div>
  {#if find}<div class="find">{@render find()}</div>{/if}
  {@render tools?.()}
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
