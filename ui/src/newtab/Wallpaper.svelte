<script lang="ts">
  /*
   * Фон страницы. Градиенты — из переменных темы, плотности совпадают с
   * GRADIENT_SPOTS в wallpaper.ts (по ним тесты проверяют контраст текста).
   * Своя картинка — из IndexedDB, поверх неё вуаль цвета --bg нужной плотности.
   */
  import type { WallpaperId } from './settings'

  let { id, imageUrl, veil }: { id: WallpaperId; imageUrl: string | null; veil: number } = $props()
</script>

<div class="wallpaper {id}" aria-hidden="true">
  {#if id === 'custom' && imageUrl}
    <div class="image" style:background-image="url({imageUrl})"></div>
    <div class="veil" style:opacity={veil}></div>
  {/if}
</div>

<style>
  .wallpaper {
    position: fixed;
    inset: 0;
    z-index: 0;
    background: var(--bg);
    pointer-events: none;
  }

  .aurora {
    background:
      radial-gradient(55% 45% at 12% 8%, color-mix(in srgb, var(--accent) 28%, transparent), transparent 70%),
      radial-gradient(45% 40% at 92% 18%, color-mix(in srgb, var(--ai) 20%, transparent), transparent 70%),
      radial-gradient(70% 55% at 50% 105%, color-mix(in srgb, var(--accent-2) 24%, transparent), transparent 70%),
      var(--bg);
  }

  .dusk {
    background: linear-gradient(
      165deg,
      color-mix(in srgb, var(--accent-2) 28%, var(--bg)) 0%,
      color-mix(in srgb, var(--accent) 20%, var(--bg)) 35%,
      var(--bg) 75%
    );
  }

  .mist {
    background:
      radial-gradient(80% 60% at 50% 0%, color-mix(in srgb, var(--accent) 20%, transparent), transparent 75%),
      var(--bg);
  }

  .image,
  .veil {
    position: absolute;
    inset: 0;
  }

  .image {
    background-position: center;
    background-size: cover;
    animation: fade-in var(--duration-slow) var(--ease);
  }

  .veil {
    background: var(--bg);
  }

  @keyframes fade-in {
    from {
      opacity: 0;
    }
  }
</style>
