<script lang="ts">
  import CopyButton from './CopyButton.svelte'

  let { lang, code, oncopy }: { lang: string; code: string; oncopy: (text: string) => Promise<void> } = $props()
</script>

<div class="block">
  <div class="bar">
    <span>{lang || 'код'}</span>
    <CopyButton text={code} label="Копировать код" {oncopy} />
  </div>
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <pre tabindex="0"><code>{code}</code></pre>
</div>

<style>
  .block {
    margin: 0 0 var(--space-3);
    overflow: hidden;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg);
  }

  .bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 2px 2px 2px var(--space-3);
    border-bottom: 1px solid var(--border);
    color: var(--text-muted);
    font-size: var(--text-xs);
  }

  pre {
    max-height: 360px;
    margin: 0;
    padding: var(--space-3);
    overflow: auto;
    font: 12px / 1.5 var(--font-mono);
    tab-size: 2;
  }

  code {
    font: inherit;
  }

  pre:focus-visible {
    outline: 2px solid var(--focus-ring);
    outline-offset: -2px;
  }
</style>
