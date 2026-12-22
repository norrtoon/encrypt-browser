<script lang="ts">
  import AddressBar from './AddressBar.svelte'
  import BlockerBadge from './BlockerBadge.svelte'
  import IconButton from './IconButton.svelte'
  import type { TabData } from './types'

  let {
    tab,
    onback,
    onforward,
    onreload,
    onstop,
    onnavigate,
    onbookmark,
    onblocker,
  }: {
    tab: TabData | null
    onback: () => void
    onforward: () => void
    onreload: () => void
    onstop: () => void
    onnavigate: (input: string) => void
    onbookmark?: () => void
    onblocker?: () => void
  } = $props()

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

  <div class="address-wrap">
    {#key tab?.id}
      <AddressBar bind:this={address} url={tab?.url ?? ''} {onnavigate}>
        {#snippet trailing()}
          {#if tab?.url && onblocker}
            <BlockerBadge count={tab.blocked} onclick={onblocker} />
          {/if}
          {#if tab?.url && onbookmark}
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
    flex: 1;
    min-width: 0;
    margin-left: var(--space-2);
  }
</style>
