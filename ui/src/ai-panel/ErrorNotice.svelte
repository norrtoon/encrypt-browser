<script lang="ts">
  /* Почему ответа нет и что с этим сделать. */
  import Icon from './Icon.svelte'
  import type { IconName } from './icons'
  import type { ChatError, ErrorKind } from './types'

  let {
    error,
    source,
    onretry,
    onkey,
  }: { error: ChatError; source: string; onretry: () => void; onkey: () => void } = $props()

  const ICON: Record<ErrorKind, IconName> = { offline: 'offline', auth: 'key', rate: 'clock', other: 'warning' }
  const title = $derived(
    {
      offline: 'Нет подключения к сети',
      auth: `${source} не принимает ключ`,
      rate: `Лимит запросов ${source} исчерпан`,
      other: 'Модель не ответила',
    }[error.kind],
  )
  const text = $derived(
    {
      offline: 'Проверьте интернет и повторите запрос.',
      auth: 'Ключ неверный или отозван. Введите новый.',
      rate: error.resetAt
        ? `Он сбросится в ${error.resetAt}. Можно подождать или выбрать другую модель в шапке.`
        : 'Подождите немного или выберите другую модель в шапке.',
      other: error.message ?? 'Попробуйте ещё раз.',
    }[error.kind],
  )
</script>

<div class="notice" role="alert">
  <span class="mark"><Icon name={ICON[error.kind]} /></span>
  <div>
    <p class="title">{title}</p>
    <p>{text}</p>
    <div class="buttons">
      {#if error.kind === 'auth'}
        <button type="button" class="btn" onclick={onkey}>Изменить ключ</button>
      {/if}
      <button type="button" class="btn" class:quiet={error.kind === 'auth'} onclick={onretry}>Повторить</button>
    </div>
  </div>
</div>

<style>
  .notice {
    display: flex;
    gap: var(--space-3);
    padding: var(--space-3);
    border: 1px solid var(--danger-border);
    border-radius: var(--radius);
    background: var(--danger-soft);
  }

  .mark {
    padding-top: 1px;
    color: var(--danger-text);
  }

  p {
    margin: 0;
    color: var(--text-secondary);
  }

  .title {
    color: var(--text);
    font-weight: var(--weight-semibold);
  }

  .buttons {
    display: flex;
    gap: var(--space-2);
    margin-top: var(--space-3);
  }
</style>
