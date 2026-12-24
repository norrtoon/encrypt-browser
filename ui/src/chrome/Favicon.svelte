<script lang="ts">
  /*
   * Значок сайта: favicon страницы. Если его нет или он не загрузился — запасной вариант:
   * буква домена на плашке цвета сайта, или глобус, если цвета нет.
   * У страниц самого браузера значок свой.
   * Цвет плашки — данные страницы (siteColor), цвет буквы подбирается под контраст.
   */
  import Icon from './Icon.svelte'
  import { inkOn } from './siteColor'
  import { internalPage, urlParts } from './url'

  let {
    url,
    icon = null,
    color,
    loading = false,
  }: { url: string; icon?: string | null; color: string | null; loading?: boolean } = $props()

  /** Адрес иконки, которая не загрузилась. */
  let failed = $state<string | null>(null)

  const letter = $derived((urlParts(url)?.host ?? '').replace(/[^\p{L}\p{N}]/gu, '').charAt(0).toUpperCase())
  const internal = $derived(internalPage(url))
  const onColor = $derived(inkOn(color))
</script>

<span class="favicon" aria-hidden="true">
  {#if loading}
    <span class="spinner"></span>
  {:else if internal}
    <Icon name={internal.icon} />
  {:else if icon && icon !== failed}
    <img src={icon} alt="" width="16" height="16" draggable="false" onerror={() => (failed = icon)} />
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

  img {
    display: block;
    object-fit: contain;
    border-radius: var(--radius-xs);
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
