<script lang="ts">
  /* Все загрузки. Строка та же, что в окошке под кнопкой. */
  import DownloadRow from '../downloads/DownloadRow.svelte'
  import { ROW_HEIGHT } from '../downloads/DownloadsPopover.svelte'
  import { isActive } from '../downloads/progress'
  import type { Download, DownloadActions } from '../downloads/types'
  import VirtualList from './VirtualList.svelte'

  let { list, query, actions, onfolder }: { list: Download[]; query: string; actions: DownloadActions; onfolder?: () => void } = $props()

  const wanted = $derived(query.trim().toLowerCase())
  const items = $derived(wanted ? list.filter((d) => `${d.name} ${d.host}`.toLowerCase().includes(wanted)) : list)
  const clearable = $derived(list.some((d) => !isActive(d) && d.state !== 'dangerous'))

  let view = $state<ReturnType<typeof VirtualList<Download>>>()
  const own: DownloadActions = $derived({
    ...actions,
    onforget: (id) => void view?.focusBeside(id).then(() => actions.onforget(id)),
  })
</script>

<div class="bar">
  <h2>Загрузки</h2>
  {#if onfolder}
    <button class="btn" type="button" onclick={onfolder}>Открыть папку «Загрузки»</button>
  {/if}
  {#if clearable}
    <button type="button" class="btn" onclick={actions.onclear}>Очистить список</button>
  {/if}
</div>

{#if items.length}
  <div class="list">
    <VirtualList bind:this={view} {items} label="Загрузки" key={(d) => d.id} height={() => ROW_HEIGHT}>
      {#snippet row(item, tabindex)}<DownloadRow {item} {tabindex} actions={own} />{/snippet}
    </VirtualList>
  </div>
{:else}
  <div class="blank">
    {#if wanted}
      <h3>Ничего не нашлось</h3>
      <p>Поиск смотрит имена файлов и сайты.</p>
    {:else}
      <h3>Загрузок пока нет</h3>
      <p>Скачанные файлы появятся здесь. Очистка списка сами файлы не удаляет.</p>
    {/if}
  </div>
{/if}
