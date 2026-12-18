<script lang="ts">
  // Временная полоса вкладок (задание 1.1): открыть, закрыть, переключить. Финальный
  // вид — макет дизайна в ./mockup, его подключает задание 1.2.
  import { activateTab, closeTab, newTab, tabLabel, tabs } from './tabs.svelte'

  function onAuxClick(event: MouseEvent, id: number) {
    // Средняя кнопка мыши закрывает вкладку, как в других браузерах.
    if (event.button === 1) closeTab(id)
  }
</script>

<div class="tabbar" role="tablist" aria-label="Вкладки">
  {#each tabs.list as tab (tab.id)}
    <div
      class="tab"
      class:active={tab.id === tabs.active}
      role="tab"
      tabindex="-1"
      aria-selected={tab.id === tabs.active}
      title={tabLabel(tab)}
      onmousedown={(event) => event.button === 0 && activateTab(tab.id)}
      onauxclick={(event) => onAuxClick(event, tab.id)}
    >
      {#if tab.favicon}
        <img class="favicon" src={tab.favicon} alt="" width="16" height="16" />
      {/if}
      <span class="label">{tabLabel(tab)}</span>
      <button
        type="button"
        class="close"
        title="Закрыть вкладку"
        aria-label="Закрыть вкладку"
        onmousedown={(event) => event.stopPropagation()}
        onclick={() => closeTab(tab.id)}>×</button
      >
    </div>
  {/each}
  <button type="button" class="new" title="Новая вкладка" aria-label="Новая вкладка" onclick={newTab}
    >+</button
  >
</div>

<style>
  .tabbar {
    display: flex;
    align-items: flex-end;
    gap: var(--space-1);
    height: 32px; /* полоса вкладок: 32 из UI_BAR_HEIGHT в crates/engine/src/mac/browser.rs */
    padding: 0 var(--space-2);
    background: var(--bg);
    overflow: hidden;
    user-select: none;
    -webkit-user-select: none;
  }

  .tab {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    flex: 0 1 200px;
    min-width: 0;
    height: 28px;
    padding: 0 var(--space-1) 0 var(--space-3);
    border-radius: var(--radius-sm) var(--radius-sm) 0 0;
    color: var(--text-secondary);
    font-size: var(--text-sm);
    cursor: default;
  }

  .tab:hover {
    background: var(--fill-hover);
  }

  .tab.active {
    background: var(--surface);
    color: var(--text);
  }

  .favicon {
    flex: none;
  }

  .label {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  button {
    display: grid;
    place-items: center;
    flex: none;
    width: 20px;
    height: 20px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-xs);
    background: transparent;
    color: inherit;
    font: inherit;
    line-height: 1;
    cursor: pointer;
  }

  button:hover {
    background: var(--fill-active);
  }

  .new {
    width: 28px;
    height: 28px;
    margin-bottom: 0;
    font-size: var(--text-lg);
    color: var(--text-secondary);
  }

  button:focus-visible {
    outline: 2px solid var(--focus-ring);
    outline-offset: 1px;
  }
</style>
