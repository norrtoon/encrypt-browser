<script lang="ts">
  import { FILLED, ICONS, type IconName } from './icons'

  let { name, size = 16, filled = false }: { name: IconName; size?: number; filled?: boolean } = $props()
  const fill = $derived(filled || FILLED.has(name))
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 16 16"
  aria-hidden="true"
  fill={fill ? 'currentColor' : 'none'}
  stroke="currentColor"
  stroke-width={fill && FILLED.has(name) ? 0 : 1.5}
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
