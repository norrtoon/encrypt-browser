<script lang="ts">
  // Подсказка «Нажмите Esc, чтобы выйти» при входе окна в полноэкранный режим.
  // Минимальный вид: финальный дизайн делает дизайн-чат. Анимация только opacity;
  // таймер одноразовый и есть только 2,5 с после входа (в покое ничего не работает).
  import { onEvent } from './ipc'

  const VISIBLE_MS = 2500

  let visible = $state(false)
  let timer: ReturnType<typeof setTimeout> | undefined

  function hide() {
    clearTimeout(timer)
    timer = undefined
    visible = false
  }

  $effect(() => {
    const off = onEvent((event) => {
      if (event.type !== 'FullscreenChanged') return
      hide()
      // Для полноэкранного видео подсказку показывает сам Chromium.
      if (event.fullscreen && !event.content) {
        visible = true
        timer = setTimeout(hide, VISIBLE_MS)
      }
    })
    return () => {
      off()
      hide()
    }
  })
</script>

<div class="hint" class:visible role="status" aria-live="polite">
  {#if visible}Нажмите <kbd>Esc</kbd>, чтобы выйти из полноэкранного режима{/if}
</div>

<style>
  .hint {
    position: fixed;
    top: 50%;
    left: 50%;
    translate: -50% -50%;
    padding: var(--space-1) var(--space-3);
    border-radius: var(--radius-full);
    background: var(--surface-overlay);
    box-shadow: var(--shadow-sm);
    color: var(--text);
    font-size: var(--text-sm);
    white-space: nowrap;
    pointer-events: none;
    opacity: 0;
    transition: opacity var(--duration) var(--ease);
  }

  .hint.visible {
    opacity: 1;
  }

  kbd {
    padding: 0 var(--space-1);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-xs);
    font: inherit;
  }
</style>
