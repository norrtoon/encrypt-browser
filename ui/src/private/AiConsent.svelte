<script lang="ts">
  /*
   * Панель ИИ в приватном окне до первого разрешения. Модель обычно внешняя, и приватный
   * режим на неё не действует. Разрешение живёт до закрытия окна.
   */
  import Icon from '../chrome/Icon.svelte'
  import '../settings/settings.css'

  let {
    source,
    local,
    onallow,
    onclose,
  }: {
    /** Куда уходит текст: «Anthropic», «OpenAI» или домен сервера. */
    source: string
    /** Модель работает на этом Mac. */
    local: boolean
    onallow: () => void
    onclose: () => void
  } = $props()

  const id = $props.id()
</script>

<section class="settings consent" aria-labelledby={id}>
  <span class="mark"><Icon name="mask" size={28} /></span>
  <h2 {id}>ИИ в приватном окне</h2>
  {#if local}
    <p>Модель работает на этом Mac, вопросы не уходят в интернет.</p>
  {:else}
    <p>
      Ваши вопросы получит <strong>{source}</strong>. Приватный режим на это не влияет: отправленное может храниться там
      по правилам сервиса.
    </p>
  {/if}
  <ul>
    <li>Текст страницы ИИ увидит, только если вы сами добавите её к вопросу.</li>
    <li>На этом Mac чат не сохранится.</li>
  </ul>
  <div class="actions">
    <button type="button" class="btn primary" onclick={onallow}>Включить в этом окне</button>
    <button type="button" class="btn" onclick={onclose}>Закрыть панель</button>
  </div>
</section>

<style>
  .consent {
    display: grid;
    align-content: center;
    gap: var(--space-3);
    height: 100%;
    padding: var(--space-6);
    background: var(--surface);
    color: var(--text);
  }

  .mark {
    color: var(--accent-text);
  }

  h2 {
    margin: 0;
    font: var(--weight-semibold) var(--text-lg) / var(--leading-tight) var(--font-display);
  }

  p,
  ul {
    margin: 0;
    color: var(--text-secondary);
    text-wrap: pretty;
  }

  strong {
    color: var(--text);
    font-weight: var(--weight-semibold);
    overflow-wrap: anywhere;
  }

  ul {
    display: grid;
    gap: var(--space-2);
    padding-left: var(--space-4);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    margin-top: var(--space-3);
  }
</style>
