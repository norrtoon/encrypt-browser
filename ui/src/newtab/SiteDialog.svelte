<script lang="ts">
  /* Диалог «Добавить сайт» / «Изменить сайт» (нативный <dialog>: фокус и Esc из коробки). */
  import { resolveInput } from './input'
  import { titleFromUrl } from './sites'

  let {
    heading,
    title: initialTitle = '',
    url: initialUrl = '',
    onsave,
    onclose,
  }: {
    heading: string
    title?: string
    url?: string
    onsave: (title: string, url: string) => void
    onclose: () => void
  } = $props()

  let dialog: HTMLDialogElement
  // Поля диалога начинаются со значений сайта и дальше живут своей жизнью.
  // svelte-ignore state_referenced_locally
  let title = $state(initialTitle)
  // svelte-ignore state_referenced_locally
  let url = $state(initialUrl)
  let error = $state('')

  $effect(() => {
    dialog.showModal()
  })

  function submit(e: SubmitEvent) {
    e.preventDefault()
    const resolved = resolveInput(url)
    if (resolved?.kind !== 'url') {
      error = 'Введите адрес сайта, например example.org'
      return
    }
    onsave(title.trim() || titleFromUrl(resolved.url), resolved.url)
    dialog.close()
  }
</script>

<dialog bind:this={dialog} {onclose} aria-labelledby="site-dialog-title">
  <form method="dialog" onsubmit={submit}>
    <h2 id="site-dialog-title">{heading}</h2>
    <label>
      <span>Название</span>
      <input bind:value={title} type="text" placeholder="Необязательно" autocomplete="off" />
    </label>
    <label>
      <span>Адрес</span>
      <input
        bind:value={url}
        type="text"
        placeholder="example.org"
        autocomplete="off"
        autocapitalize="off"
        spellcheck="false"
        aria-invalid={!!error}
        aria-describedby={error ? 'site-dialog-error' : undefined}
        oninput={() => (error = '')}
      />
    </label>
    {#if error}<p class="error" id="site-dialog-error" role="alert">{error}</p>{/if}
    <div class="actions">
      <button type="button" class="btn" onclick={() => dialog.close()}>Отмена</button>
      <button type="submit" class="btn primary">Сохранить</button>
    </div>
  </form>
</dialog>

<style>
  dialog {
    width: min(360px, calc(100vw - 32px));
    padding: var(--space-5);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--surface-overlay);
    color: var(--text);
    box-shadow: var(--shadow-lg);
    animation: pop-in var(--duration) var(--ease);
  }

  dialog::backdrop {
    background: var(--scrim);
  }

  h2 {
    margin: 0 0 var(--space-4);
    font-size: var(--text-lg);
    font-weight: var(--weight-semibold);
  }

  label {
    display: grid;
    gap: var(--space-1);
    margin-bottom: var(--space-3);
  }

  label span {
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  input {
    height: 34px;
    padding: 0 var(--space-3);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--bg);
    color: var(--text);
    font: inherit;
  }

  input::placeholder {
    color: var(--text-muted);
  }

  input:focus-visible,
  .btn:focus-visible {
    outline: 2px solid var(--focus-ring);
    outline-offset: 1px;
  }

  input[aria-invalid='true'] {
    border-color: var(--danger-text);
  }

  .error {
    margin: calc(-1 * var(--space-1)) 0 var(--space-3);
    color: var(--danger-text);
    font-size: var(--text-sm);
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--space-2);
    margin-top: var(--space-4);
  }

  .btn {
    height: 32px;
    padding: 0 var(--space-4);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--surface-raised);
    color: var(--text);
    font: inherit;
    font-weight: var(--weight-medium);
  }

  .btn.primary {
    border-color: transparent;
    background: var(--accent);
    color: var(--on-accent);
  }

  .btn:active {
    transform: scale(0.97);
  }

  @keyframes pop-in {
    from {
      opacity: 0;
      transform: scale(0.96);
    }
  }
</style>
