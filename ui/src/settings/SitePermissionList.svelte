<script lang="ts">
  /* Сохранённые ответы сайтам. «Спрашивать» — ответ забыт, сайт спросит снова. */
  import Icon from '../chrome/Icon.svelte'
  import { PERMISSIONS, type PermissionKind, type PermissionValue, type SitePermissions } from '../permissions/types'

  let {
    sites,
    onchange,
    onforget,
  }: {
    sites: SitePermissions[]
    onchange: (host: string, kind: PermissionKind, value: PermissionValue) => void
    onforget: (host: string) => void
  } = $props()
</script>

{#if sites.length}
  <ul aria-label="Сайты с разрешениями">
    {#each sites as site (site.host)}
      <li>
        <div class="head">
          <b>{site.host}</b>
          <button type="button" class="btn quiet" aria-label="Забыть разрешения {site.host}" onclick={() => onforget(site.host)}
            >Забыть сайт</button
          >
        </div>
        <div class="values">
          {#each PERMISSIONS.filter((p) => site.values[p.kind]) as p (p.kind)}
            <label>
              <Icon name={p.icon} size={14} />{p.name}
              <select
                value={site.values[p.kind]}
                onchange={(e) => onchange(site.host, p.kind, e.currentTarget.value as PermissionValue)}
              >
                <option value="ask">Спрашивать</option>
                <option value="allow">Разрешено</option>
                <option value="deny">Запрещено</option>
              </select>
            </label>
          {/each}
        </div>
      </li>
    {/each}
  </ul>
{:else}
  <p>Пока ни один сайт не получил ответа. Когда вы разрешите или запретите что-то сайту, он появится здесь.</p>
{/if}

<style>
  ul {
    margin: var(--space-2) 0 0;
    padding: 0;
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    list-style: none;
  }

  li {
    padding: var(--space-2) var(--space-2) var(--space-3) var(--space-4);
    /* Сайтов бывают сотни: за пределами экрана браузер их не раскладывает. */
    content-visibility: auto;
    contain-intrinsic-size: auto 88px;
  }

  li + li {
    border-top: 1px solid var(--border);
  }

  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
  }

  b {
    min-width: 0;
    font-weight: var(--weight-medium);
    overflow-wrap: anywhere;
  }

  .head .btn {
    flex: none;
  }

  .values {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2) var(--space-5);
  }

  label {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--text-secondary);
  }

  select {
    height: 28px;
    padding: 0 var(--space-1);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-sm);
    background: var(--bg);
    color: var(--text);
    font: inherit;
  }

  select:focus-visible {
    outline: 2px solid var(--focus-ring);
    outline-offset: 1px;
  }

  p {
    margin: 0;
    color: var(--text-secondary);
  }
</style>
