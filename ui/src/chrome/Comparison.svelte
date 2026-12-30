<script lang="ts">
  import { onMount, tick } from 'svelte'
  import { compare } from './compare'
  import { onEvent, send } from './ipc'
  import { displayTitle, urlParts } from './url'
  import IconButton from './IconButton.svelte'
  import type { TabData } from './types'

  let { pair, request, close, resize }: { pair: TabData[]; request: number; close: () => void; resize: (height: number) => void } = $props()
  let result = $state<Record<number, string>>({})
  let timeout = $state(false)
  const rows = $derived(compare(result[0] ?? '', result[1] ?? ''))

  let body: HTMLElement
  let results: HTMLElement
  onMount(() => {
    let mounted = true
    const stop = onEvent(event => {
      if (event.type === 'ComparisonText' && event.request === request) {
        const i = pair.findIndex(tab => Number(tab.id) === event.id)
        if (i !== -1) result[i] = event.text
        if (result[0] !== undefined && result[1] !== undefined) {
          void tick().then(() => {
            if (mounted) resize(Math.min(440, body.offsetHeight - results.clientHeight + (results.firstElementChild?.scrollHeight ?? results.scrollHeight) + 1))
          })
        }
      }
      if (event.type === 'TabsChanged' && pair.some((tab, i) => Number(tab.id) !== event.pair?.[i])) close()
      if (event.type === 'TabUpdated' && pair.some(tab => Number(tab.id) === event.tab.id && tab.url !== event.tab.url)) close()
    })
    send({ type: 'CompareTabs', request })
    const timer = setTimeout(() => (timeout = true), 4500)
    return () => { mounted = false; stop(); clearTimeout(timer) }
  })
</script>

<div bind:this={body} role="dialog" aria-label="Сравнение страниц">
  <header><h2>Сравнение страниц</h2><IconButton icon="close" label="Закрыть" onclick={close} /></header>
  <div class="columns titles">
    {#each pair as tab}
      <div><strong>{displayTitle(tab.title, tab.url)}</strong><small>{urlParts(tab.url)?.host}</small></div>
    {/each}
  </div>
  <div class="results" bind:this={results}><div>
    {#if result[0] === undefined || result[1] === undefined}
      <p role="status">{timeout ? 'Не удалось прочитать обе страницы. Попробуйте после загрузки.' : 'Читаю страницы…'}</p>
    {:else if !result[0].trim() || !result[1].trim()}
      <p>На одной из страниц нет доступного текста.</p>
    {:else}
      {#each rows as row}
        <div class="entry">
          <small>{row.label}</small>
          <div class="columns"><span dir="auto">{row.left}</span><span dir="auto">{row.right}</span></div>
        </div>
      {/each}
    {/if}
  </div></div>
  <footer>Сравнение выполнено на этом Mac.</footer>
</div>

<style>
  [role="dialog"] { display: flex; height: 100vh; flex-direction: column; color: var(--text); overflow-wrap: anywhere; }
  header { display: flex; justify-content: space-between; align-items: center; padding: 12px 14px 6px 20px; }
  h2 { font-size: var(--text-lg); font-weight: 600; letter-spacing: -.35px; margin: 0; }
  .columns { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 24px; line-height: 1.5; }
  .titles { padding: 10px 20px 14px; border-bottom: 1px solid var(--border); }
  strong, small { display: block; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  small, footer { color: var(--text-secondary); font-size: var(--text-sm); }
  .results { overflow: auto; padding: 0 20px; flex: 1; }
  .entry { padding: 12px 0; border-bottom: 1px solid var(--border); font-variant-numeric: tabular-nums; }
  .entry small { margin-bottom: 5px; }
  footer { padding: 12px 20px; background: var(--fill-hover); }
</style>
