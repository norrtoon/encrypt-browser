<script lang="ts">
  /* Плашка «ИИ управляет вкладкой», та же, что над страницей (chrome/BrowserChrome). */
  import Icon from './Icon.svelte'

  let {
    host,
    confirming,
    onstop,
    onshow,
  }: { host: string; confirming: boolean; onstop: () => void; onshow: () => void } = $props()
</script>

<div class="bar">
  <Icon name="sparkle" size={12} />
  {#if confirming}
    <button type="button" class="text link" onclick={onshow}>Ждёт вашего решения</button>
  {:else}
    <span class="text">Управляет: {host}</span>
  {/if}
  <button type="button" class="stop" onclick={onstop}>Остановить</button>
</div>

<style>
  .bar {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    margin: 0 var(--space-3) var(--space-2);
    padding: var(--space-1) var(--space-1) var(--space-1) var(--space-3);
    border: 1px solid var(--ai-border);
    border-radius: var(--radius-full);
    background: var(--surface-overlay);
    box-shadow: var(--ai-glow);
    color: var(--ai-text);
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    animation: bar-in var(--duration) var(--ease);
  }

  .text {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .link {
    padding: 0;
    border: 0;
    border-radius: var(--radius-xs);
    background: none;
    color: inherit;
    text-decoration: underline;
    text-underline-offset: 2px;
  }

  .stop {
    min-height: 24px;
    padding: 0 var(--space-3);
    border: 0;
    border-radius: var(--radius-full);
    background: var(--ai);
    color: var(--on-ai);
  }

  .stop:hover {
    background: var(--ai-hover);
  }

  @keyframes bar-in {
    from {
      opacity: 0;
      transform: translateY(6px);
    }
  }
</style>
