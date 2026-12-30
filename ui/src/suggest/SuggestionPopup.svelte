<script lang="ts">
  /* Список подсказок в окошке поверх страницы. */
  import SuggestionList from './SuggestionList.svelte'
  import type { Suggestions } from './suggestions.svelte'

  let { list }: { list: Suggestions } = $props()
</script>

<SuggestionList
  items={list.items}
  query={list.query}
  selected={list.selected}
  engine=""
  onpick={(item, { newTab }) => list.pick(newTab, list.items.indexOf(item))}
/>
