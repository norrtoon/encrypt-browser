<script lang="ts" module>
  export const MIN_WIDTH = 340
  export const MAX_WIDTH = 560
  export const DEFAULT_WIDTH = 400
  /** Уже этого страница рядом с панелью не помещается: панель ложится поверх неё. */
  export const OVERLAY_BELOW = 760
  /** Ещё уже: панель на всю ширину, менять размер нечем. */
  export const FULL_BELOW = 480
</script>

<script lang="ts">
  /*
   * Место панели в окне: справа от страницы, ширина меняется мышью или стрелками.
   * В узком окне панель ложится поверх страницы, в совсем узком занимает всю ширину.
   */
  import type { Snippet } from 'svelte'

  let {
    open,
    width,
    onresize,
    page,
    panel,
  }: { open: boolean; width: number; onresize: (width: number) => void; page: Snippet; panel: Snippet } = $props()

  let total = $state(0)
  const overlay = $derived(total > 0 && total < OVERLAY_BELOW)
  const full = $derived(total > 0 && total < FULL_BELOW)
  const limit = $derived(Math.max(MIN_WIDTH, Math.min(MAX_WIDTH, total - (overlay ? 48 : 360))))
  const shown = $derived(full ? total : Math.min(width, limit))

  let drag: { x: number; width: number } | null = null
  const resize = (w: number) => onresize(Math.round(Math.max(MIN_WIDTH, Math.min(limit, w))))

  function down(e: PointerEvent) {
    if (e.button !== 0) return
    ;(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId)
    drag = { x: e.clientX, width: shown }
  }

  function key(e: KeyboardEvent) {
    const step = e.shiftKey ? 40 : 10
    if (e.key === 'ArrowLeft') resize(shown + step)
    else if (e.key === 'ArrowRight') resize(shown - step)
    else if (e.key === 'Home') resize(MIN_WIDTH)
    else if (e.key === 'End') resize(limit)
    else return
    e.preventDefault()
  }

  /** Появление и уход: только transform и opacity, длительность из темы (0 при «Уменьшить движение»). */
  function slide(node: Element, { fast = false } = {}) {
    const token = getComputedStyle(node).getPropertyValue(fast ? '--duration-fast' : '--duration-slow')
    return {
      duration: Number.parseFloat(token) || 0,
      easing: (t: number) => 1 - (1 - t) ** 3,
      css: (t: number, u: number) => `opacity: ${t}; transform: translateX(${u * 24}px)`,
    }
  }
</script>

<div class="dock" class:overlay bind:clientWidth={total}>
  <div class="page">{@render page()}</div>
  {#if open}
    <div class="panel" style:width="{shown}px" in:slide out:slide={{ fast: true }}>
      {#if !full}
      <!-- Разделитель с клавиатурой: role=separator с фокусом — интерактивный элемент по ARIA. -->
      <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
      <div
        class="handle"
        role="separator"
        tabindex="0"
        aria-label="Ширина панели ИИ"
        aria-orientation="vertical"
        aria-valuemin={MIN_WIDTH}
        aria-valuemax={limit}
        aria-valuenow={shown}
        onpointerdown={down}
        onpointermove={(e) => drag && resize(drag.width + drag.x - e.clientX)}
        onpointerup={() => (drag = null)}
        onpointercancel={() => (drag = null)}
        ondblclick={() => resize(DEFAULT_WIDTH)}
        onkeydown={key}
      ></div>
      {/if}
      {@render panel()}
    </div>
  {/if}
</div>

<style>
  .dock {
    position: relative;
    display: flex;
    width: 100%;
    height: 100%;
    min-height: 0;
    overflow: hidden;
  }

  .page {
    position: relative;
    flex: 1;
    min-width: 0;
    overflow: hidden;
  }

  .panel {
    position: relative;
    flex: none;
    max-width: 100%;
    height: 100%;
    border-left: 1px solid var(--border);
    background: var(--surface);
  }

  .overlay .panel {
    position: absolute;
    top: 0;
    right: 0;
    z-index: 2;
    box-shadow: var(--shadow-lg);
  }

  .handle {
    position: absolute;
    top: 0;
    bottom: 0;
    left: -4px;
    z-index: 3;
    width: 8px;
    cursor: col-resize;
    touch-action: none;
  }

  .handle::after {
    content: '';
    position: absolute;
    inset: 0 3px;
    background: var(--ai);
    opacity: 0;
    transition: opacity var(--duration-fast) var(--ease);
  }

  .handle:hover::after,
  .handle:active::after,
  .handle:focus-visible::after {
    opacity: 1;
  }

  .handle:focus-visible {
    outline: none;
  }
</style>
