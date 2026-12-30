<script lang="ts">
  /* Одна загрузка: имя, состояние, ход и действия. Высота постоянная, см. ROW_HEIGHT. */
  import Icon from '../chrome/Icon.svelte'
  import IconButton from '../chrome/IconButton.svelte'
  import { visibleText } from '../text'
  import { extension, fraction, isActive, splitName, statusText } from './progress'
  import type { Download, DownloadActions } from './types'

  let { item, tabindex = 0, actions }: { item: Download; tabindex?: 0 | -1; actions: DownloadActions } = $props()

  const name = $derived(visibleText(item.name))
  const [head, tail] = $derived(splitName(name))
  const part = $derived(fraction(item))
  const bad = $derived(item.state === 'failed' || item.state === 'dangerous')
  const openable = $derived(item.state === 'done' && !item.gone)
</script>

<div class="download" class:bad class:faded={item.state === 'cancelled' || item.gone}>
  <span class="file" aria-hidden="true">
    {#if item.state === 'dangerous'}<Icon name="warning" />{:else}{extension(item.name) || '…'}{/if}
  </span>

  <div class="about">
    {#if openable}
      <button type="button" class="name" data-main {tabindex} title="Открыть {name}" aria-label={name} onclick={() => actions.onopen(item.id)}
        ><span>{head}</span><span>{tail}</span></button
      >
    {:else}
      <!-- Строка списка: с клавиатуры на неё встают, чтобы прочитать состояние. -->
      <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
      <span class="name" data-main {tabindex} title={name}><span>{head}</span><span>{tail}</span></span>
    {/if}
    {#if isActive(item)}
      <div
        class="track"
        class:paused={item.state === 'paused'}
        role="progressbar"
        aria-label={name}
        aria-valuenow={part === null ? undefined : Math.floor(part * 100)}
        aria-valuetext={statusText(item)}
      >
        {#if part !== null}<span style:transform="scaleX({part})"></span>{/if}
      </div>
    {/if}
    <p class="status">{statusText(item)}</p>
  </div>

  <div class="tools">
    {#if item.state === 'running'}
      <IconButton icon="pause" label="Приостановить" {tabindex} onclick={() => actions.onpause(item.id)} />
      <IconButton icon="close" label="Отменить загрузку" {tabindex} onclick={() => actions.oncancel(item.id)} />
    {:else if item.state === 'paused'}
      <IconButton icon="play" label="Продолжить" {tabindex} onclick={() => actions.onresume(item.id)} />
      <IconButton icon="close" label="Отменить загрузку" {tabindex} onclick={() => actions.oncancel(item.id)} />
    {:else if item.state === 'dangerous'}
      <button type="button" class="text" {tabindex} onclick={() => actions.onkeep(item.id)}>Оставить</button>
      <button type="button" class="text strong" {tabindex} onclick={() => actions.ondiscard(item.id)}>Удалить</button>
    {:else}
      {#if openable}
        <IconButton icon="search" label="Показать в Finder" {tabindex} onclick={() => actions.onreveal(item.id)} />
      {:else if item.retryable !== false}
        <IconButton icon="retry" label="Скачать заново" {tabindex} onclick={() => actions.onretry(item.id)} />
      {/if}
      <IconButton icon="close" label="Убрать из списка" {tabindex} onclick={() => actions.onforget(item.id)} />
    {/if}
  </div>
</div>

<style>
  .download {
    position: relative;
    display: flex;
    align-items: center;
    gap: var(--space-3);
    height: 100%;
    padding: 0 var(--space-2) 0 var(--space-3);
    border-radius: var(--radius);
  }

  .download:hover {
    background: var(--fill-hover);
  }

  .file {
    display: grid;
    flex: none;
    place-items: center;
    width: 36px;
    height: 36px;
    border-radius: var(--radius-sm);
    background: var(--fill-active);
    color: var(--text-secondary);
    font-size: 10px;
    font-weight: var(--weight-semibold);
  }

  .bad .file {
    background: var(--danger-soft);
    color: var(--danger-text);
  }

  .about {
    flex: 1;
    min-width: 0;
  }

  .name {
    display: flex;
    max-width: 100%;
    padding: 0;
    border: 0;
    border-radius: var(--radius-xs);
    outline: 0;
    background: none;
    color: var(--text);
    font: inherit;
    font-weight: var(--weight-medium);
    text-align: left;
    text-overflow: ellipsis;
    unicode-bidi: isolate;
    white-space: nowrap;
  }

  .name span {
    flex: none;
    white-space: pre;
  }

  .name span:first-child {
    flex: 0 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  button.name::after,
  .name:focus-visible::after {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: var(--radius);
  }

  .name:focus-visible::after {
    outline: 2px solid var(--focus-ring);
    outline-offset: -2px;
    pointer-events: none;
  }

  .faded .name {
    color: var(--text-secondary);
    text-decoration: line-through;
  }

  .status {
    margin: 0;
    overflow: hidden;
    color: var(--text-secondary);
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .bad .status {
    color: var(--danger-text);
  }

  .track {
    height: 4px;
    margin: 5px 0 3px;
    overflow: hidden;
    border-radius: var(--radius-full);
    background: var(--fill-active);
  }

  .track span {
    display: block;
    height: 100%;
    border-radius: inherit;
    background: var(--accent);
    transform-origin: left;
  }

  .paused span {
    background: var(--border-strong);
  }

  .tools {
    position: relative;
    z-index: 1;
    display: flex;
    flex: none;
    gap: 2px;
  }

  .text {
    min-height: 28px;
    padding: 0 var(--space-2);
    border: 1px solid transparent;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--text-secondary);
    font: inherit;
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
  }

  .text:hover {
    background: var(--fill-active);
    color: var(--text);
  }

  .strong {
    border-color: var(--border-strong);
    background: var(--surface-raised);
    color: var(--text);
  }

  .text:focus-visible {
    outline: 2px solid var(--focus-ring);
  }
</style>
