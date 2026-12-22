<script lang="ts">
  /*
   * Ответ модели. Дерево из markdown.ts выводится текстовыми узлами: {@html} здесь запрещён.
   * Ссылка не переходит сама: адрес уходит в onlink, вкладку открывает ядро.
   */
  import CodeBlock from './CodeBlock.svelte'
  import { parseMarkdown, type Block, type Inline } from './markdown'

  let {
    text,
    onlink,
    oncopy,
  }: { text: string; onlink: (url: string) => void; oncopy: (text: string) => Promise<void> } = $props()

  const blocks = $derived(parseMarkdown(text))

  function follow(e: MouseEvent, url: string) {
    e.preventDefault()
    if (e.button < 2) onlink(url)
  }
</script>

{#snippet inline(nodes: Inline[])}
  {#each nodes as n, i (i)}{#if n.type === 'text'}{n.text}{:else if n.type === 'code'}<code>{n.text}</code
      >{:else if n.type === 'strong'}<strong>{@render inline(n.children)}</strong>{:else if n.type === 'em'}<em
        >{@render inline(n.children)}</em
      >{:else if n.type === 'del'}<del>{@render inline(n.children)}</del>{:else if n.type === 'br'}<br
      />{:else if n.type === 'link'}<a
        href={n.url}
        title={n.url}
        rel="noreferrer noopener"
        draggable="false"
        onclick={(e) => follow(e, n.url)}
        onauxclick={(e) => follow(e, n.url)}>{@render inline(n.children)}</a
      >{#if n.host}<span class="real-host">({n.host})</span>{/if}{/if}{/each}
{/snippet}

{#snippet tree(nodes: Block[])}
  {#each nodes as b, i (i)}
    {#if b.type === 'paragraph'}
      <p>{@render inline(b.children)}</p>
    {:else if b.type === 'heading'}
      <svelte:element this={`h${Math.min(b.level + 2, 6)}`} class="h" class:big={b.level < 3}
        >{@render inline(b.children)}</svelte:element
      >
    {:else if b.type === 'code'}
      <CodeBlock lang={b.lang} code={b.text} {oncopy} />
    {:else if b.type === 'list'}
      <svelte:element this={b.ordered ? 'ol' : 'ul'} start={b.ordered && b.start !== 1 ? b.start : undefined}>
        {#each b.items as item, n (n)}<li>{@render tree(item)}</li>{/each}
      </svelte:element>
    {:else if b.type === 'quote'}
      <blockquote>{@render tree(b.children)}</blockquote>
    {:else if b.type === 'table'}
      <!-- Широкая таблица прокручивается внутри себя, поэтому ей нужен фокус с клавиатуры. -->
      <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
      <div class="table" tabindex="0" role="region" aria-label="Таблица">
        <table>
          <thead>
            <tr>{#each b.head as cell, n (n)}<th style:text-align={b.align[n]}>{@render inline(cell)}</th>{/each}</tr>
          </thead>
          <tbody>
            {#each b.rows as row, r (r)}
              <tr>{#each row as cell, n (n)}<td style:text-align={b.align[n]}>{@render inline(cell)}</td>{/each}</tr>
            {/each}
          </tbody>
        </table>
      </div>
    {:else}
      <hr />
    {/if}
  {/each}
{/snippet}

<div class="md">{@render tree(blocks)}</div>

<style>
  .md {
    overflow-wrap: anywhere;
    line-height: 1.55;
  }

  .md :global(> :first-child),
  li > :global(:first-child),
  blockquote > :global(:first-child) {
    margin-top: 0;
  }

  .md :global(> :last-child),
  li > :global(:last-child),
  blockquote > :global(:last-child) {
    margin-bottom: 0;
  }

  p,
  ul,
  ol,
  blockquote,
  .table {
    margin: 0 0 var(--space-3);
  }

  .h {
    margin: var(--space-4) 0 var(--space-2);
    font-size: var(--text-base);
    font-weight: var(--weight-semibold);
    line-height: var(--leading-tight);
  }

  .h.big {
    font-size: var(--text-md);
  }

  ul,
  ol {
    padding-left: var(--space-5);
  }

  li + li {
    margin-top: var(--space-1);
  }

  li > p {
    margin-bottom: var(--space-1);
  }

  li > :global(ul),
  li > :global(ol) {
    margin-top: var(--space-1);
  }

  li::marker {
    color: var(--text-muted);
  }

  blockquote {
    padding-left: var(--space-3);
    border-left: 2px solid var(--border-strong);
    color: var(--text-secondary);
  }

  a {
    border-radius: var(--radius-xs);
    color: var(--accent-text);
    text-decoration: underline;
    text-decoration-thickness: 1px;
    text-underline-offset: 2px;
  }

  a:focus-visible,
  .table:focus-visible {
    outline: 2px solid var(--focus-ring);
    outline-offset: 1px;
  }

  .real-host {
    margin-left: var(--space-1);
    color: var(--warning-text);
  }

  code {
    padding: 1px var(--space-1);
    border-radius: var(--radius-xs);
    background: var(--fill-active);
    font: 12px / 1.4 var(--font-mono);
  }

  .table {
    overflow-x: auto;
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }

  table {
    width: 100%;
    border-collapse: collapse;
    font-size: var(--text-sm);
    font-variant-numeric: tabular-nums;
    overflow-wrap: normal;
  }

  th,
  td {
    padding: 6px var(--space-3);
    text-align: left;
    vertical-align: top;
  }

  th {
    color: var(--text-secondary);
    font-weight: var(--weight-medium);
    white-space: nowrap;
  }

  tbody tr {
    border-top: 1px solid var(--border);
  }

  hr {
    margin: var(--space-4) 0;
    border: 0;
    border-top: 1px solid var(--border);
  }
</style>
