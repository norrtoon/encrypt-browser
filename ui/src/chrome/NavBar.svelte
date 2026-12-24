<script lang="ts">
  import AddressBar from './AddressBar.svelte'
  import BlockerBadge from './BlockerBadge.svelte'
  import IconButton from './IconButton.svelte'
  import type { Suggestions } from '../suggest/suggestions.svelte'
  import type { NavSlots, TabData } from './types'
  import { internalPage } from './url'

  let {
    tab,
    onback,
    onforward,
    onreload,
    onstop,
    onnavigate,
    onbookmark,
    onblocker,
    suggestions,
    prompt,
    marks,
    tools,
  }: NavSlots & {
    tab: TabData | null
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

<div class="nav">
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
          {#if tab?.url && onblocker}
            <BlockerBadge count={tab.blocked} onclick={onblocker} />
          {/if}
          {#if tab?.url && onbookmark && !internalPage(tab.url)}
            <IconButton
              icon="star"
              size={24}
              tone="accent"
              label={tab.bookmarked ? 'Убрать из закладок' : 'Добавить в закладки'}
              pressed={tab.bookmarked}
              onclick={onbookmark}
            />
          {/if}
        {/snippet}
      </AddressBar>
    {/key}
  </div>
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
  }
</style>
