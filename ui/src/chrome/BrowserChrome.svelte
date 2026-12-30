<script lang="ts">
  /*
   * Верхняя часть окна браузера в двух режимах:
   *  - horizontal: полоса вкладок + панель навигации;
   *  - vertical: боковая панель.
   * Страница сайта — в слоте page (только превью: в приложении страница — отдельная
   * вьюшка CEF под полосой интерфейса).
   * Компонент не владеет состоянием: данные приходят пропсами, действия уходят колбэками.
   */
  import type { Snippet } from 'svelte'
  import Icon from './Icon.svelte'
  import NavBar from './NavBar.svelte'
  import Sidebar from './Sidebar.svelte'
  import SiteTint from './SiteTint.svelte'
  import TabStrip from './TabStrip.svelte'
  import type { Suggestions } from '../suggest/suggestions.svelte'
  import type { ChromeActions, NavSlots, TabData, TabGroup, TabLayout } from './types'

  let {
    tabs,
    groups,
    activeId,
    layout,
    sidebarCollapsed,
    aiPanelOpen = false,
    fullscreen = false,
    suggestions,
    privateWindow = false,
    actions,
    nav: slots = {},
    bookmarksBar,
    page,
  }: {
    tabs: TabData[]
    groups: TabGroup[]
    activeId: string | null
    layout: TabLayout
    sidebarCollapsed: boolean
    aiPanelOpen?: boolean
    /** Окно во весь экран: место под «светофор» не нужно. */
    fullscreen?: boolean
    /** Подсказки адресной строки; в превью их нет. */
    suggestions?: Suggestions
    /** Приватное окно: пометка и штриховка полосы. Цвета ставит тема (`privateWindow`). */
    privateWindow?: boolean
    actions: ChromeActions
    nav?: NavSlots
    bookmarksBar?: Snippet
    page?: Snippet
  } = $props()

  const active = $derived(tabs.find((t) => t.id === activeId) ?? null)

  /* В узком окне боковая панель сворачивается сама. */
  const NARROW = 720
  let width = $state(Infinity)
  const collapsed = $derived(sidebarCollapsed || width < NARROW)

  let nav: ReturnType<typeof NavBar> | undefined = $state()

  let strip: ReturnType<typeof TabStrip> | undefined = $state()

  /** Вкладку перенесли из другого окна и отпустили в точке `x`. */
  export function placeTab(id: string, x: number) {
    void strip?.placeTab(id, x)
  }

  /** Фокус в адресную строку (горизонтальный режим). */
  export function focusAddress(select = false) {
    nav?.focusAddress(select)
  }

  /** Введённый адрес не поддерживается. */
  export function rejectAddress() {
    nav?.rejectAddress()
  }

  // Вертикальный режим пока есть только в превью, где заданы все действия.
  const none = () => {}
</script>

<div class="chrome {layout}" bind:clientWidth={width}>
  {#if layout === 'horizontal'}
    <header class="toolbar" class:private={privateWindow}>
      <SiteTint color={active?.siteColor ?? null} />
      <div class="toolbar-content">
        <TabStrip
          bind:this={strip}
          {tabs}
          {activeId}
          {aiPanelOpen}
          trafficLights={!fullscreen}
          {privateWindow}
          onselect={actions.onselect}
          onclose={actions.onclose}
          onadd={actions.onadd}
          onreorder={actions.onreorder}
          ondragout={actions.ondragout}
          onplace={actions.onplace}
          onmove={actions.onmove}
          ontogglemute={actions.ontogglemute}
          ontabmenu={actions.ontabmenu}
          onai={actions.onai}
          onmenu={actions.onmenu}
        />
        <NavBar
          bind:this={nav}
          tab={active}
          pair={tabs.filter(t => t.pane).sort((a, b) => a.pane! - b.pane!)}
          onselect={actions.onselect}
          {privateWindow}
          onback={actions.onback}
          onforward={actions.onforward}
          onreload={actions.onreload}
          onstop={actions.onstop}
          onnavigate={actions.onnavigate}
          onbookmark={actions.onbookmark}
          onblocker={actions.onblocker}
          {suggestions}
          {...slots}
        />
        {@render bookmarksBar?.()}
      </div>
    </header>
  {:else}
    <div class="side">
      <SiteTint color={active?.siteColor ?? null} />
      <Sidebar
        {tabs}
        {groups}
        {activeId}
        {collapsed}
        {aiPanelOpen}
        onselect={actions.onselect}
        onclose={actions.onclose}
        onadd={actions.onadd}
        onreorder={actions.onreorder}
        onmove={actions.onmove}
        ontogglemute={actions.ontogglemute}
        ontogglegroup={actions.ontogglegroup ?? none}
        ontogglecollapse={actions.ontogglesidebar ?? none}
        onback={actions.onback}
        onforward={actions.onforward}
        onreload={actions.onreload}
        onstop={actions.onstop}
        onnavigate={actions.onnavigate}
        onbookmark={actions.onbookmark ?? none}
        onblocker={actions.onblocker ?? none}
        onai={actions.onai ?? none}
        onsettings={actions.onmenu ?? none}
      />
    </div>
  {/if}

  {#if page}
    <main class="page" class:ai={active?.aiControlled}>
      <div class="page-scroll">{@render page()}</div>
      {#if active?.aiControlled}
        <!-- Рамка управления вкладкой: страницей сейчас управляет ИИ-агент. -->
        <div class="ai-frame" aria-hidden="true"></div>
        <div class="ai-banner" role="status">
          <Icon name="sparkle" size={12} />
          <span>ИИ управляет вкладкой</span>
          <button type="button" onclick={actions.onstopai}>Остановить</button>
        </div>
      {/if}
    </main>
  {/if}
</div>

<style>
  .chrome {
    container: chrome / inline-size;
    display: flex;
    width: 100%;
    height: 100%;
    min-height: 0;
    overflow: hidden;
    background: var(--panel);
    color: var(--text);
  }

  .horizontal {
    flex-direction: column;
  }

  .toolbar,
  .side {
    position: relative;
    flex: none;
  }

  .toolbar-content,
  .side > :global(.sidebar) {
    position: relative;
    z-index: 1;
  }

  .toolbar {
    border-bottom: 1px solid var(--border);
  }

  /* Штриховка: приватное окно узнают и без цвета. Гаснет к адресной строке. */
  .private::before {
    content: '';
    position: absolute;
    inset: 0;
    background: repeating-linear-gradient(135deg, var(--fill-hover) 0 6px, transparent 6px 14px);
    mask-image: linear-gradient(to bottom, black 30%, transparent 75%);
    pointer-events: none;
  }

  .side {
    display: flex;
    min-height: 0;
  }

  .page {
    position: relative;
    flex: 1;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
    background: var(--bg);
  }

  .page-scroll {
    height: 100%;
    overflow: auto;
  }

  /* В вертикальном режиме страница — «лист» с отступом и скруглением. */
  .vertical .page {
    margin: var(--space-2) var(--space-2) var(--space-2) 0;
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow);
  }

  .ai-frame {
    position: absolute;
    inset: 0;
    border-radius: inherit;
    box-shadow:
      inset 0 0 0 2px var(--ai-border),
      inset 0 0 24px var(--ai-soft);
    pointer-events: none;
    animation: banner-fade var(--duration) var(--ease);
  }

  @keyframes banner-fade {
    from {
      opacity: 0;
    }
  }

  .ai-banner {
    position: absolute;
    top: var(--space-3);
    left: 50%;
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-1) var(--space-1) var(--space-1) var(--space-3);
    border: 1px solid var(--ai-border);
    border-radius: var(--radius-full);
    background: var(--surface-overlay);
    box-shadow: var(--shadow), var(--ai-glow);
    color: var(--ai-text);
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    transform: translateX(-50%);
    animation: banner-in var(--duration) var(--ease);
  }

  .ai-banner button {
    padding: 2px var(--space-2);
    border: 0;
    border-radius: var(--radius-full);
    background: var(--ai);
    color: var(--on-ai);
    font: inherit;
  }

  .ai-banner button:focus-visible {
    outline: 2px solid var(--focus-ring);
    outline-offset: 2px;
  }

  @keyframes banner-in {
    from {
      opacity: 0;
      transform: translateX(-50%) translateY(-6px);
    }
  }
</style>
