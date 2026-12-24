<script lang="ts">
  /*
   * Превью 2.D1, только для разработки: npm run dev → /#data. Параметры:
   *   #data?view=history|bookmarks|downloads&n=10000&mode=light&palette=rose&window=400
   *   #data?view=window&state=downloads|bookmark|camera|location|notifications|capture|suggest
   */
  import { PALETTES } from '../../theme/palette'
  import { setTheme } from '../../theme/theme'
  import LibraryPage from '../LibraryPage.svelte'
  import type { LibrarySection } from '../types'
  import { FakeLibrary, NOW } from './fakeLibrary.svelte'
  import WindowPreview from './WindowPreview.svelte'

  const params = new URLSearchParams(location.hash.split('?')[1] ?? '')
  const view = params.get('view') ?? 'history'
  const mode = params.get('mode')
  setTheme({
    mode: mode === 'light' ? 'light' : 'dark',
    palette: PALETTES.find((p) => p.id === params.get('palette'))?.id ?? 'violet',
    customAccent: null,
  })

  let width = $state(Number(params.get('window')) || 0)
  let windowState = $state(params.get('state') ?? 'downloads')
  let inWindow = $state(view === 'window')
  const amount = Number(params.get('n') ?? 40)
  let fake = $state.raw(new FakeLibrary(view === 'window' ? 'history' : (view as LibrarySection), amount))

  const STATES = [
    ['downloads', 'Загрузки'],
    ['bookmark', 'Звёздочка'],
    ['camera', 'Камера и микрофон'],
    ['location', 'Геопозиция'],
    ['notifications', 'Уведомления'],
    ['capture', 'Камера работает'],
    ['suggest', 'Подсказки'],
  ]
</script>

<div class="preview">
  <div class="controls">
    <strong>Данные браузера</strong>
    <label><input type="checkbox" bind:checked={inWindow} /> Окно и окошки</label>
    {#if inWindow}
      <label>Состояние
        <select bind:value={windowState}>{#each STATES as [id, name] (id)}<option value={id}>{name}</option>{/each}</select>
      </label>
    {:else}
      <label>Записей
        <select
          value={amount}
          onchange={(e) => (fake = new FakeLibrary(fake.section, Number(e.currentTarget.value)))}
        >{#each [0, 8, 40, 10_000] as n (n)}<option value={n}>{n}</option>{/each}</select>
      </label>
    {/if}
    <label>Тема
      <select value={mode ?? 'dark'} onchange={(e) => setTheme({ mode: e.currentTarget.value as 'dark' | 'light' })}>
        <option value="dark">Тёмная</option><option value="light">Светлая</option>
      </select>
    </label>
    <label>Окно
      <select bind:value={width}>{#each [0, 600, 400] as w (w)}<option value={w}>{w || 'вся ширина'}</option>{/each}</select>
    </label>
    <span role="status">{fake.last}</span>
  </div>
  <div class="window" style:width={width ? `${width}px` : '100%'}>
    {#if inWindow}
      {#key windowState}<WindowPreview {fake} state={windowState} />{/key}
    {:else}
      {#key fake}<LibraryPage data={fake.data} section={fake.section} now={NOW} clock={() => NOW} actions={fake.actions} />{/key}
    {/if}
  </div>
</div>

<style>
  .preview {
    display: flex;
    flex-direction: column;
    height: 100%;
  }

  .controls {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    gap: var(--space-2) var(--space-4);
    padding: var(--space-2) var(--space-4);
    border-bottom: 1px solid var(--border);
    background: var(--surface);
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  select {
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-sm);
    background: var(--surface-raised);
    color: var(--text);
    font: inherit;
  }

  .window {
    flex: 1;
    min-height: 0;
    max-width: 100%;
    margin: 0 auto;
  }
</style>
