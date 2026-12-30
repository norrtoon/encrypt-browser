<script lang="ts" module>
  /** Размер окошка для ядра: оно рисуется ниже полосы интерфейса, отдельной вьюшкой. */
  export const POPOVER_WIDTH = 320
  export const POPOVER_HEIGHT = 252
</script>

<script lang="ts">
  /* Окошко у звёздочки. Закладка уже сохранена, здесь её правят или убирают. */
  import '../settings/settings.css'
  import BookmarkForm from './BookmarkForm.svelte'
  import type { FolderOption } from './tree'
  import type { BookmarkDraft } from './types'

  let {
    added = true,
    fromBar = false,
    draft,
    folders,
    onsave,
    onremove,
    onclose,
  }: {
    added?: boolean
    fromBar?: boolean
    draft: BookmarkDraft
    folders: FolderOption[]
    onsave: (draft: BookmarkDraft) => void
    onremove: () => void
    onclose: () => void
  } = $props()
  const heading = $derived(draft.url === null ? 'Изменить папку' : added ? 'Закладка добавлена' : 'Изменить закладку')
</script>

<svelte:window onkeydown={(e) => e.key === 'Escape' && onclose()} />

<div
  class="settings popover"
  role="dialog"
  aria-label={heading}
  style:width="{POPOVER_WIDTH}px"
  style:height={fromBar ? "100vh" : POPOVER_HEIGHT + "px"}
>
  <h2>{heading}</h2>
  <BookmarkForm {draft} {folders} address={fromBar && draft.url !== null} save="Готово" cancel={fromBar ? 'Отмена' : 'Удалить'} {onsave} oncancel={fromBar ? onclose : onremove} />
</div>

<style>
  .popover {
    max-width: 100%;
    overflow: auto;
    padding: var(--space-4);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--surface-overlay);
    box-shadow: var(--shadow-lg);
    color: var(--text);
    cursor: default;
  }

  h2 {
    margin: 0 0 var(--space-3);
    font-size: var(--text-base);
    font-weight: var(--weight-semibold);
  }
</style>
