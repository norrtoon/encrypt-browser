<script lang="ts">
  /*
   * Окраска панели под сайт (SPEC §8, п. 5): цвет приходит один раз при загрузке
   * страницы, смена — плавное проявление нового слоя поверх старого за 200 мс.
   * Анимируется только opacity. Работает, когда на <html> есть класс site-tint
   * (флаг темы siteTint); иначе слой скрыт.
   */
  import { untrack } from 'svelte'

  let { color }: { color: string | null } = $props()

  let seq = 0
  let layers = $state<{ key: number; color: string | null }[]>([])

  $effect.pre(() => {
    const next = color
    untrack(() => {
      const last = layers[layers.length - 1]
      if (last && last.color === next) return
      // Держим не больше двух слоёв: уходящий и проявляющийся.
      layers = [...layers.slice(-1), { key: ++seq, color: next }]
    })
  })
</script>

<div class="tint" aria-hidden="true">
  {#each layers as layer, i (layer.key)}
    <div
      class="layer"
      class:empty={!layer.color}
      class:old={i < layers.length - 1}
      style:--site-tint={layer.color ?? 'transparent'}
      onanimationend={() => {
        // Погасший слой убираем, чтобы в покое не оставалось ни слоёв, ни анимаций.
        if (i < layers.length - 1) layers = layers.filter((l) => l.key !== layer.key)
      }}
    ></div>
  {/each}
</div>

<style>
  .tint {
    position: absolute;
    inset: 0;
    z-index: 0;
    overflow: hidden;
    border-radius: inherit;
    pointer-events: none;
  }

  :global(html:not(.site-tint)) .tint {
    display: none;
  }

  .layer {
    position: absolute;
    inset: 0;
    background: var(--site-tint);
    opacity: var(--tint-strength, 0.16);
    animation: tint-in var(--site-tint-duration) var(--ease);
  }

  :global([data-mode='light']) .layer {
    --tint-strength: 0.12;
  }

  .layer.empty {
    opacity: 0;
  }

  /* Уходящий слой гаснет одновременно с проявлением нового. */
  .layer.old {
    animation: tint-out var(--site-tint-duration) var(--ease) forwards;
  }

  @keyframes tint-out {
    to {
      opacity: 0;
    }
  }

  @keyframes tint-in {
    from {
      opacity: 0;
    }
  }
</style>
