<script lang="ts">
  /*
   * Вопрос пользователю перед действием ИИ. Факты (сайт, адреса, данные) показаны отдельно
   * от пояснения модели. Фокус карточка не забирает, «Разрешить» включается через ARM_DELAY,
   * Enter подтверждает только переход (confirm.ts).
   */
  import Icon from './Icon.svelte'
  import type { IconName } from './icons'
  import { ARM_DELAY, canAllow, decisionsFor, originOf, scopeOf, visibleText } from './confirm'
  import type { ConfirmKind, ConfirmRequest, ConfirmState, Decision } from './types'

  let {
    request,
    state: status,
    ondecide,
  }: { request: ConfirmRequest; state: ConfirmState; ondecide: (decision: Decision) => void } = $props()

  const ICON: Record<ConfirmKind, IconName> = { form: 'form', purchase: 'cart', navigate: 'globe', script: 'code' }
  const RESULT: Record<Exclude<ConfirmState, 'pending'>, string> = {
    once: 'Разрешено один раз',
    site: 'Разрешено на этом сайте',
    denied: 'Отклонено',
    cancelled: 'Отменено',
  }

  const host = (url: string) => {
    try {
      return new URL(url).host || url
    } catch {
      return url
    }
  }
  const title = $derived(
    request.kind === 'form'
      ? 'Отправить форму?'
      : request.kind === 'purchase'
        ? `Купить за ${visibleText(request.total)}?`
        : request.kind === 'navigate'
          ? `Перейти на ${host(request.targetUrl)}?`
          : 'Выполнить код на странице?',
  )
  const strict = $derived(!decisionsFor(request).includes('site'))
  /** Покупка и код: необратимо, поэтому кнопка янтарная, а не цвета ИИ. */
  const risky = $derived(request.kind === 'purchase' || request.kind === 'script')
  const pending = $derived(status === 'pending')

  let armed = $state(false)
  let enterIgnored = $state(false)
  $effect(() => {
    if (!pending) return
    const timer = setTimeout(() => (armed = true), ARM_DELAY)
    return () => clearTimeout(timer)
  })

  function allow(decision: Decision) {
    if (canAllow(request.kind, 'pointer', armed)) ondecide(decision)
  }

  function key(e: KeyboardEvent, decision: Decision) {
    if (e.key !== 'Enter') return
    // Без этого Enter превратился бы в обычный клик по кнопке.
    e.preventDefault()
    if (canAllow(request.kind, 'enter', armed, e.repeat)) ondecide(decision)
    else enterIgnored = true
  }
</script>

{#snippet address(url: string)}
  {@const u = URL.canParse(url) ? new URL(url) : null}
  <span class="address"
    >{#if u}<span class="dim" class:insecure={u.protocol === 'http:'}>{u.protocol}//</span><b>{u.host}</b><span class="dim"
        >{visibleText(u.pathname + u.search + u.hash)}</span
      >{:else}{visibleText(url)}{/if}</span
  >
{/snippet}

{#snippet facts()}
  <dl class:receipt={request.kind === 'purchase'}>
    {#if request.kind === 'navigate'}
      <dt>Сейчас</dt>
      <dd>{host(request.pageUrl)}</dd>
      <dt>Новый адрес</dt>
      <dd>{@render address(request.targetUrl)}</dd>
    {:else}
      <dt>Сайт</dt>
      <dd>{host(request.pageUrl)}</dd>
    {/if}
    {#if request.kind === 'form'}
      {#if originOf(request.targetUrl) !== originOf(request.pageUrl)}
        <dt class="warn">Уйдёт на другой сайт</dt>
        <dd>{@render address(request.targetUrl)}</dd>
      {/if}
      <dt>Кнопка</dt>
      <dd>{visibleText(request.button)}</dd>
      {#each request.fields as f, i (i)}
        <dt>{visibleText(f.name)}</dt>
        <dd>{visibleText(f.value)}</dd>
      {/each}
    {:else if request.kind === 'purchase'}
      {#each request.items as item, i (i)}
        <dt>{visibleText(item.name)}</dt>
        <dd>{visibleText(item.price)}</dd>
      {/each}
      <dt>Оплата</dt>
      <dd>{visibleText(request.payment)}</dd>
      <dt class="total">Итого</dt>
      <dd class="total">{visibleText(request.total)}</dd>
    {/if}
  </dl>
  {#if request.kind === 'script'}
    <!-- Строки переносятся: код не спрячешь за правым краем. -->
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <pre tabindex="0" aria-label="Код, который выполнит ИИ"><code>{visibleText(request.code)}</code></pre>
    <p class="note">Строк: {request.code.split('\n').length}. Код увидит и сможет изменить всё на этой странице.</p>
  {/if}
{/snippet}

{#if pending}
  <section class="card" class:strict aria-label="ИИ просит разрешения" data-confirm={request.id}>
    <h3 tabindex="-1"><span class="kind"><Icon name={ICON[request.kind]} /></span>{title}</h3>
    {@render facts()}
    {#if request.reason}
      <p class="reason"><span>Пояснение ИИ:</span> {visibleText(request.reason)}</p>
    {/if}
    <div class="buttons">
      <button type="button" class="btn" onclick={() => ondecide('deny')}>Отклонить</button>
      <button
        type="button"
        class="btn primary"
        class:risky
        aria-disabled={!armed}
        onclick={() => allow('once')}
        onkeydown={(e) => key(e, 'once')}>Разрешить один раз</button
      >
      {#if !strict}
        <button
          type="button"
          class="btn quiet wide"
          aria-disabled={!armed}
          title="Не спрашивать об этом действии на {scopeOf(request)}"
          onclick={() => allow('site')}
          onkeydown={(e) => key(e, 'site')}
          >Разрешать на этом сайте{#if request.kind === 'navigate'}: {host(request.targetUrl)}{/if}</button
        >
      {/if}
    </div>
    <p class="hint" class:on={enterIgnored} role="status">
      {#if enterIgnored}Enter здесь не подтверждает. Нажмите пробел или кнопку мышью.{/if}
    </p>
  </section>
{:else}
  <details class="result">
    <summary>
      <span class="mark" class:ok={status === 'once' || status === 'site'}
        ><Icon name={status === 'once' || status === 'site' ? 'check' : 'minus'} size={12} /></span
      >
      <span>{RESULT[status as Exclude<ConfirmState, 'pending'>]}</span>
      <span class="what">{title.replace(/\?$/, '')}</span>
      <span class="chevron"><Icon name="chevron" size={12} /></span>
    </summary>
    <div class="past">{@render facts()}</div>
  </details>
{/if}

<style>
  .card {
    padding: var(--space-4);
    border: 1px solid var(--ai-border);
    border-radius: var(--radius-lg);
    background: var(--surface-raised);
    animation: card-in var(--duration) var(--ease);
  }

  .strict {
    border-color: var(--warning-border);
  }

  h3 {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    margin: 0 0 var(--space-3);
    font-size: var(--text-md);
    font-weight: var(--weight-semibold);
    line-height: var(--leading-tight);
    overflow-wrap: anywhere;
  }

  h3:focus-visible {
    outline: 2px solid var(--focus-ring);
    outline-offset: 2px;
    border-radius: var(--radius-xs);
  }

  .kind {
    color: var(--ai-text);
  }

  .strict .kind {
    color: var(--warning-text);
  }

  dl {
    display: grid;
    grid-template-columns: minmax(72px, auto) minmax(0, 1fr);
    gap: 6px var(--space-4);
    max-height: 260px;
    margin: 0;
    overflow-y: auto;
  }

  dt {
    max-width: 180px;
    color: var(--text-secondary);
    overflow-wrap: anywhere;
  }

  dt.warn {
    color: var(--warning-text);
  }

  dd {
    margin: 0;
    overflow-wrap: anywhere;
    white-space: pre-wrap;
  }

  .receipt dd {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }

  .total {
    padding-top: 6px;
    color: var(--text);
    font-weight: var(--weight-semibold);
  }

  .address b {
    font-weight: var(--weight-semibold);
  }

  .dim {
    color: var(--text-secondary);
  }

  .insecure {
    color: var(--warning-text);
  }

  pre {
    max-height: 240px;
    margin: var(--space-3) 0 var(--space-2);
    padding: var(--space-3);
    overflow-y: auto;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg);
    font: 12px / 1.5 var(--font-mono);
    overflow-wrap: anywhere;
    white-space: pre-wrap;
  }

  pre:focus-visible {
    outline: 2px solid var(--focus-ring);
  }

  code {
    font: inherit;
  }

  .note,
  .reason {
    margin: var(--space-3) 0 0;
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  .note {
    margin-top: 0;
  }

  .reason span {
    color: var(--text-muted);
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    margin-top: var(--space-4);
  }

  .buttons .btn {
    flex: 1 1 auto;
  }

  .buttons .wide {
    flex-basis: 100%;
    overflow-wrap: anywhere;
  }

  .buttons .primary {
    transition: opacity var(--duration-fast) var(--ease);
  }

  .hint {
    margin: 0;
    color: var(--warning-text);
    font-size: var(--text-sm);
  }

  .hint.on {
    padding-top: var(--space-2);
  }

  .result {
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }

  summary {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: 7px var(--space-3);
    border-radius: var(--radius);
    font-weight: var(--weight-medium);
    list-style: none;
  }

  summary:hover {
    background: var(--fill-hover);
  }

  summary > span:nth-child(2) {
    flex: none;
  }

  .what {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    color: var(--text-muted);
    font-weight: var(--weight-regular);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .mark,
  .chevron {
    color: var(--text-muted);
  }

  .mark.ok {
    color: var(--success-text);
  }

  .chevron {
    transition: transform var(--duration-fast) var(--ease);
  }

  .result[open] .chevron {
    transform: rotate(180deg);
  }

  .past {
    padding: var(--space-1) var(--space-3) var(--space-3);
  }

  @keyframes card-in {
    from {
      opacity: 0;
      transform: translateY(6px);
    }
  }
</style>
