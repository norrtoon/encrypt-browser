<script lang="ts">
  /* Знак «сайт сейчас видит или слышит». Виден всё время, пока работает камера или микрофон. */
  import Icon from '../chrome/Icon.svelte'

  let { camera, microphone, onclick }: { camera: boolean; microphone: boolean; onclick: (e: MouseEvent) => void } =
    $props()

  const label = $derived(
    camera && microphone ? 'Камера и микрофон работают' : camera ? 'Камера работает' : 'Микрофон работает',
  )
</script>

{#if camera || microphone}
  <button type="button" aria-label="{label}. Управление" title={label} aria-haspopup="menu" {onclick}>
    {#if camera}<Icon name="camera" size={14} />{/if}
    {#if microphone}<Icon name="mic" size={14} />{/if}
  </button>
{/if}

<style>
  button {
    display: flex;
    flex: none;
    align-items: center;
    gap: 2px;
    height: 22px;
    margin-right: var(--space-1);
    padding: 0 7px;
    border: 0;
    border-radius: var(--radius-full);
    background: var(--danger);
    color: var(--on-danger);
  }

  button:hover {
    background: var(--danger-hover);
  }

  button:focus-visible {
    outline: 2px solid var(--focus-ring);
    outline-offset: 1px;
  }
</style>
