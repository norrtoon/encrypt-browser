<script lang="ts">
  /*
   * Новая вкладка приватного окна: поиск и что режим делает, а чего нет. Частых сайтов и
   * обоев нет, страница ничего не читает и не хранит.
   */
  import Icon from '../chrome/Icon.svelte'
  import { themeFromQuery } from '../theme/query'
  import { initTheme } from '../theme/theme'
  import { engineFromQuery, type SearchEngine } from './engines'
  import SearchBox from './SearchBox.svelte'

  let { go = (url: string) => location.assign(url) }: { go?: (url: string) => void } = $props()

  let browserEngine = $state.raw(engineFromQuery(location.search))
  let picked = $state.raw<SearchEngine | null>(null)

  // Настройки сменились: ядро меняет адрес страницы без перезагрузки.
  function onpopstate() {
    initTheme(themeFromQuery(location.search))
    const next = engineFromQuery(location.search)
    if (next.id !== browserEngine.id || next.template !== browserEngine.template) picked = null
    browserEngine = next
  }
</script>

<svelte:window {onpopstate} />

<main>
  <h1><Icon name="mask" size={36} />Приватное окно</h1>
  <SearchBox engine={picked ?? browserEngine} {browserEngine} onengine={(e) => (picked = e)} ongo={go} />

  <div class="facts">
    <section>
      <h2>Не останется на этом Mac</h2>
      <ul>
        <li>История: открытые страницы и поисковые запросы.</li>
        <li>Данные сайтов: файлы cookie и входы в аккаунты. Они удалятся, когда вы закроете все приватные окна.</li>
      </ul>
    </section>
    <section>
      <h2>От чего не защищает</h2>
      <ul>
        <li>Посещения видят сами сайты, провайдер и те, кто управляет сетью, например на работе.</li>
        <li>Скачанные файлы и добавленные закладки останутся.</li>
      </ul>
    </section>
  </div>
</main>

<style>
  main {
    display: grid;
    align-content: center;
    gap: var(--space-8);
    width: 100%;
    max-width: 632px;
    min-height: 100%;
    margin: 0 auto;
    padding: var(--space-6) var(--space-4) max(var(--space-6), 6vh);
  }

  h1 {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: var(--space-3);
    margin: 0 0 calc(var(--space-2) * -1);
    font-family: var(--font-display);
    font-size: 34px;
    font-weight: 300;
    letter-spacing: -0.01em;
    line-height: 1.1;
  }

  h1 :global(svg) {
    flex: none;
    color: var(--accent-text);
  }

  .facts {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
    gap: var(--space-6);
    padding: 0 var(--space-2);
  }

  h2 {
    margin: 0 0 var(--space-2);
    font-size: var(--text-md);
    font-weight: var(--weight-semibold);
  }

  ul {
    display: grid;
    gap: var(--space-2);
    margin: 0;
    padding-left: var(--space-4);
    color: var(--text-secondary);
    text-wrap: pretty;
  }
</style>
