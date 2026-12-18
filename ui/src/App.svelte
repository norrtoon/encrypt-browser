<script lang="ts">
  // Заглушка интерфейса. Панель браузера появится в задании 0.3.
</script>

<main>
  <div class="card">
    <span class="mark" aria-hidden="true">✦</span>
    <h1>Encrypt</h1>
    <p>Интерфейс браузера появится на следующих этапах.</p>
    <button type="button">Кнопка с акцентом</button>
  </div>
</main>

<style>
  main {
    display: grid;
    place-items: center;
    height: 100%;
  }

  .card {
    display: grid;
    justify-items: center;
    gap: 12px;
    padding: 32px 40px;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }

  .mark {
    color: var(--ai);
    font-size: 24px;
  }

  h1 {
    margin: 0;
    font-size: 20px;
    font-weight: 600;
  }

  p {
    margin: 0;
    color: var(--text-muted);
  }

  button {
    padding: 6px 14px;
    border: 0;
    border-radius: var(--radius);
    background: var(--accent);
    color: var(--on-accent);
    font: inherit;
    cursor: pointer;
    transition:
      transform var(--duration-fast) var(--ease),
      opacity var(--duration-fast) var(--ease);
  }

  button:hover {
    opacity: 0.9;
  }

  button:active {
    transform: scale(0.97);
  }

  button:focus-visible {
    outline: 2px solid var(--accent-hover);
    outline-offset: 2px;
  }
</style>
