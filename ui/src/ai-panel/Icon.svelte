<script lang="ts">
  import { FILLED, ICONS, type IconName } from './icons'

  let { name, size = 16 }: { name: IconName; size?: number } = $props()
  const filled = $derived(FILLED.has(name))
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 16 16"
  aria-hidden="true"
  fill={filled ? 'currentColor' : 'none'}
  stroke={filled ? 'none' : 'currentColor'}
  stroke-width="1.5"
  stroke-linecap="round"
  stroke-linejoin="round"
>
  <path d={ICONS[name]} />
</svg>

<style>
  svg {
    display: block;
    flex: none;
  }
</style>
