<script lang="ts">
  /* Нативный <dialog>: ловушка фокуса и Esc из коробки. */
  import type { Snippet } from 'svelte'

  let { title, onclose, children }: { title: string; onclose: () => void; children: Snippet } = $props()

  let dialog: HTMLDialogElement
  const id = $props.id()

  $effect(() => {
    const opener = document.activeElement
    dialog.showModal()
    // Диалог удаляют из страницы, не закрывая, поэтому фокус возвращаем сами.
    return () => {
      if (opener instanceof HTMLElement && opener.isConnected) opener.focus()
    }
  })
</script>

<dialog bind:this={dialog} {onclose} aria-labelledby={id}>
  <h2 {id}>{title}</h2>
  {@render children()}
</dialog>

<style>
  dialog {
    width: min(440px, calc(100vw - 32px));
    padding: var(--space-5);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--surface-overlay);
    box-shadow: var(--shadow-lg);
    color: var(--text);
    animation: pop-in var(--duration) var(--ease);
  }

  dialog::backdrop {
    background: var(--scrim);
  }

  h2 {
    margin: 0 0 var(--space-4);
    font-size: var(--text-lg);
    font-weight: var(--weight-semibold);
    line-height: var(--leading-tight);
    overflow-wrap: anywhere;
  }

  dialog :global(.actions) {
    display: flex;
    justify-content: flex-end;
    gap: var(--space-2);
    margin-top: var(--space-5);
  }

  @keyframes pop-in {
    from {
      opacity: 0;
      transform: scale(0.97);
    }
  }
</style>
