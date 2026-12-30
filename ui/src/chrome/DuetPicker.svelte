<script lang="ts">
  import { tick } from 'svelte'
  import Favicon from './Favicon.svelte'
  import Icon from './Icon.svelte'
  import type { TabData } from './types'
  import { displayTitle, urlParts } from './url'

  let { tabs, choose }: { tabs: TabData[]; choose: (id?: number) => void } = $props()
  let list: HTMLElement
  $effect(() => { void tick().then(() => list?.querySelector('button')?.focus()) })

  function move(event: KeyboardEvent) {
    if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp') return
    event.preventDefault()
    const buttons = [...list.querySelectorAll('button')]
    const i = buttons.indexOf(event.target as HTMLButtonElement)
    buttons[(i + (event.key === 'ArrowDown' ? 1 : -1) + buttons.length) % buttons.length]?.focus()
  }
</script>

<div class="picker" role="dialog" aria-label="Открыть справа" bind:this={list}>
  <h2>Открыть справа</h2>
  <div class="choices">
    {#each tabs as tab (tab.id)}
      <button title={tab.url || 'Новая вкладка'} onclick={() => choose(Number(tab.id))} onkeydown={move}>
        <Favicon url={tab.url} icon={tab.favicon} color={tab.siteColor} />
        <span>{displayTitle(tab.title, tab.url)}<small>{urlParts(tab.url)?.host || 'Новая вкладка'}</small></span>
      </button>
    {/each}
  </div>
  <button class="new" onclick={() => choose()} onkeydown={move}><Icon name="plus" />Новая вкладка</button>
</div>

<style>
  [role="dialog"] { height: 100vh; padding: 6px; display: flex; flex-direction: column; color: var(--text); }
  h2 { margin: 0 10px; line-height: 34px; font-size: var(--text-base); font-weight: 600; }
  .choices { overflow: auto; flex: 1; }
  button { display: flex; align-items: center; gap: 12px; width: 100%; height: 48px; padding: 0 10px;
    border: 0; border-radius: var(--radius-sm); color: inherit; background: transparent; font: inherit; text-align: left; }
  button:hover, button:focus-visible { background: var(--fill-hover); }
  button:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: -2px; }
  span, small { display: block; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  small { font-size: var(--text-xs); color: var(--text-secondary); margin-top: 2px; }
  .new { color: var(--accent-text); height: 38px; flex: none; border-top: 1px solid var(--border); }
</style>
