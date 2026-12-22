<script lang="ts">
  /* Кнопка копирования. Галочка держится, пока курсор или фокус на кнопке: таймер не нужен. */
  import Icon from './Icon.svelte'

  let { text, label, oncopy }: { text: string; label: string; oncopy: (text: string) => Promise<void> } = $props()

  let state = $state<'idle' | 'done' | 'failed'>('idle')
  const title = $derived(state === 'done' ? 'Скопировано' : state === 'failed' ? 'Не удалось скопировать' : label)
  const reset = () => (state = 'idle')

  async function copy() {
    try {
      await oncopy(text)
      state = 'done'
    } catch {
      state = 'failed'
    }
  }
</script>

<button type="button" class="icon-btn" aria-label={title} {title} onclick={copy} onpointerleave={reset} onblur={reset}>
  <Icon name={state === 'done' ? 'check' : state === 'failed' ? 'warning' : 'copy'} size={14} />
</button>
<span class="sr-only" role="status">{state === 'idle' ? '' : title}</span>
