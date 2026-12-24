<script lang="ts">
  /*
   * Запрос разрешения на месте адреса, внутри полосы интерфейса: сайт там рисовать не может,
   * поэтому не подделает и не перекроет вопрос. Фокус не забирает. «Разрешить» и «Только сейчас»
   * включаются через ARM_DELAY, а Enter их не нажимает: он мог предназначаться странице.
   */
  import Icon from '../chrome/Icon.svelte'
  import { decisionsFor, iconOf, requestText, type PermissionDecision, type PermissionRequest } from './types'

  let { request, ondecide }: { request: PermissionRequest; ondecide: (id: string, decision: PermissionDecision) => void } =
    $props()

  /** Столько вопрос должен провисеть, прежде чем его можно разрешить: защита от клика по инерции. */
  const ARM_DELAY = 600
  const LABELS: Record<PermissionDecision, { full: string; short: string }> = {
    deny: { full: 'Не разрешать', short: 'Нет' },
    once: { full: 'Только сейчас', short: 'Сейчас' },
    allow: { full: 'Разрешить', short: 'Да' },
  }

  let room = $state(0)
  let full = $state(0)
  const clipped = $derived(full > room)

  let armed = $state(false)
  let enterIgnored = $state(false)
  $effect(() => {
    void request.id
    armed = false
    enterIgnored = false
    const timer = setTimeout(() => (armed = true), ARM_DELAY)
    return () => clearTimeout(timer)
  })

  function decide(decision: PermissionDecision) {
    if (decision === 'deny' || armed) ondecide(request.id, decision)
  }

  function onkeydown(e: KeyboardEvent, decision: PermissionDecision) {
    if (decision === 'deny' || (e.key !== 'Enter' && !e.repeat)) return
    e.preventDefault()
    if (e.key === 'Enter') enterIgnored = true
  }
</script>

<div class="prompt" role="group" aria-label="Запрос разрешения">
  <span class="icons" aria-hidden="true">{#each request.kinds as kind (kind)}<Icon name={iconOf(kind)} size={14} />{/each}</span>
  <p role="alert">
    <!-- Длинный домен обрезается слева: конец, по которому узнают сайт, виден всегда. Многоточие
         показывает, что это не весь домен: иначе от aurora-travel.com остался бы «avel.com». -->
    {#if clipped}<span class="cut" aria-hidden="true">…</span>{/if}
    <b title={request.host} bind:clientWidth={room}><span bind:offsetWidth={full}>{request.host}</span></b>
    <span class="what">{requestText(request.kinds)}</span>
    {#if enterIgnored}<span class="sr-only">Enter здесь не разрешает, нажмите пробел.</span>{/if}
  </p>
  {#each decisionsFor(request.kinds) as decision (decision)}
    <button
      type="button"
      aria-label={LABELS[decision].full}
      aria-disabled={decision !== 'deny' && !armed}
      title={decision !== 'deny' && enterIgnored ? 'Enter не разрешает: нажмите пробел или кнопку мышью' : undefined}
      onclick={() => decide(decision)}
      onkeydown={(e) => onkeydown(e, decision)}
      ><span class="full">{LABELS[decision].full}</span><span class="short">{LABELS[decision].short}</span></button
    >
  {/each}
</div>

<style>
  .prompt {
    container: prompt / inline-size;
    display: flex;
    align-items: center;
    gap: var(--space-1);
    width: 100%;
    height: 30px;
    padding: 0 3px 0 var(--space-3);
    border-radius: var(--radius);
    background: var(--surface-raised);
    box-shadow: inset 0 0 0 1px var(--accent-border);
    color: var(--text);
    animation: appear var(--duration) var(--ease);
  }

  .icons {
    display: flex;
    flex: none;
    gap: 2px;
    margin-right: var(--space-1);
    color: var(--accent-text);
  }

  p {
    display: flex;
    flex: 1;
    gap: 5px;
    min-width: 0;
    margin: 0;
    white-space: nowrap;
  }

  b {
    display: flex;
    justify-content: flex-end;
    min-width: 0;
    overflow: hidden;
    font-weight: var(--weight-semibold);
  }

  b span {
    flex: none;
  }

  .cut {
    margin-right: -5px;
  }

  .what {
    flex: none;
    color: var(--text-secondary);
  }

  /* Все ответы выглядят одинаково: интерфейс не подталкивает к «Разрешить». */
  button {
    flex: none;
    height: 24px;
    padding: 0 var(--space-2);
    border: 0;
    border-radius: var(--radius-sm);
    background: var(--fill-active);
    color: var(--text);
    font: inherit;
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
    white-space: nowrap;
  }

  button:hover {
    background: linear-gradient(var(--fill-active), var(--fill-active)), var(--fill-active);
  }

  button:focus-visible {
    outline: 2px solid var(--focus-ring);
  }

  button[aria-disabled='true'] {
    opacity: 0.5;
  }

  .short {
    display: none;
  }

  @container prompt (max-width: 680px) {
    .full {
      display: none;
    }

    .short {
      display: inline;
    }
  }

  /* Совсем узко: что просит сайт, говорит значок. */
  @container prompt (max-width: 380px) {
    .what {
      position: absolute;
      clip-path: inset(50%);
    }
  }

  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }

  @keyframes appear {
    from {
      opacity: 0;
    }
  }
</style>
