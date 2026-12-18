<script lang="ts">
  /*
   * Значок сайта. Настоящие favicon придут от ядра; пока — запасной вариант:
   * буква домена на плашке цвета сайта, или глобус, если цвета нет.
   * Цвет плашки — данные страницы (siteColor), цвет буквы подбирается под контраст.
   */
  import Icon from './Icon.svelte'
  import { inkOn } from './siteColor'
  import { urlParts } from './url'

  let { url, color, loading = false }: { url: string; color: string | null; loading?: boolean } = $props()

  const letter = $derived((urlParts(url)?.host ?? '').replace(/[^\p{L}\p{N}]/gu, '').charAt(0).toUpperCase())
  const onColor = $derived(inkOn(color))
</script>

<span class="favicon" aria-hidden="true">
  {#if loading}
    <span class="spinner"></span>
  {:else if color && letter}
    <span class="tile" style:--fav={color} style:--fav-on={onColor}>{letter}</span>
  {:else}
    <Icon name="globe" />
  {/if}
</span>

<style>
  .favicon {
    display: inline-grid;
    place-items: center;
    flex: none;
    width: 16px;
    height: 16px;
    color: var(--text-muted);
  }

  .tile {
    display: grid;
    place-items: center;
    width: 16px;
    height: 16px;
    border-radius: var(--radius-xs);
    background: var(--fav);
    color: var(--fav-on);
    font-size: 10px;
    font-weight: var(--weight-semibold);
    line-height: 1;
  }

  /* Индикатор загрузки: вращение только пока страница грузится. */
  .spinner {
    width: 14px;
    height: 14px;
    border: 2px solid var(--border-strong);
    border-top-color: var(--accent-text);
    border-radius: var(--radius-full);
    animation: spin 0.8s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .spinner {
      animation: none;
    }
  }
</style>
