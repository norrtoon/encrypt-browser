<script lang="ts">
  /* Палитра или свой акцент. Остальные оттенки считает theme/palette.ts. */
  import { isHex } from '../theme/color'
  import { PALETTES, type PaletteId } from '../theme/palette'

  let {
    palette,
    customAccent,
    onchange,
    onpreview,
  }: {
    palette: PaletteId
    customAccent: string | null
    onchange: (patch: { palette?: PaletteId; customAccent: string | null }) => void
    onpreview: (patch: { customAccent: string | null }) => void
  } = $props()

  const current = $derived(PALETTES.find((p) => p.id === palette) ?? PALETTES[0])
  let badHex = $state(false)

  function typed(value: string) {
    const v = value.trim().toLowerCase()
    const hex = v.startsWith('#') ? v : `#${v}`
    badHex = !/^#[0-9a-f]{6}$/.test(hex) || !isHex(hex)
    if (!badHex) onchange({ customAccent: hex })
  }
</script>

<div class="palettes" role="radiogroup" aria-label="Цвет">
  {#each PALETTES as p (p.id)}
    <label>
      <input
        type="radio"
        name="palette"
        checked={!customAccent && palette === p.id}
        onchange={() => {
          badHex = false
          onchange({ palette: p.id, customAccent: null })
        }}
      />
      <!-- Образец — цвет из данных палитры, а не цвет темы. -->
      <span class="swatch" style:background="linear-gradient(135deg, {p.accent}, {p.accent2})"></span>
      <span>{p.name}</span>
    </label>
  {/each}
  <label>
    <input
      type="radio"
      name="palette"
      checked={!!customAccent}
      onchange={() => onchange({ customAccent: customAccent ?? current.accent })}
    />
    <span class="swatch own" style:background={customAccent}>{customAccent ? '' : '+'}</span>
    <span>Свой</span>
  </label>
</div>

{#if customAccent}
  <div class="accent">
    <input
      type="color"
      aria-label="Выбрать свой цвет"
      value={customAccent}
      oninput={(e) => onpreview({ customAccent: e.currentTarget.value })}
      onchange={(e) => {
        badHex = false
        onchange({ customAccent: e.currentTarget.value })
      }}
    />
    <input
      type="text"
      aria-label="Код цвета"
      value={customAccent}
      maxlength="7"
      spellcheck="false"
      autocomplete="off"
      aria-invalid={badHex}
      aria-describedby="accent-help"
      onchange={(e) => typed(e.currentTarget.value)}
    />
    <span id="accent-help" class={badHex ? 'error' : 'help'}
      >{badHex ? 'Нужен код вида #22c55e' : 'Оттенок подстроится, чтобы текст читался'}</span
    >
  </div>
{/if}

<style>
  .palettes {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-3) var(--space-4);
  }

  label {
    position: relative;
    display: grid;
    justify-items: center;
    gap: 6px;
    min-width: 72px;
    color: var(--text-secondary);
    font-size: var(--text-sm);
  }

  label input {
    position: absolute;
    inset: 0;
    z-index: 1;
    width: 100%;
    height: 100%;
    margin: 0;
    opacity: 0;
  }

  .swatch {
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    border-radius: var(--radius-full);
    color: var(--text-secondary);
    font-size: var(--text-lg);
  }

  .own {
    border: 1px solid var(--border-strong);
  }

  input:checked + .swatch {
    outline: 2px solid var(--accent-text);
    outline-offset: 3px;
  }

  input:checked ~ span:last-child {
    color: var(--text);
    font-weight: var(--weight-medium);
  }

  label:has(input:focus-visible) {
    outline: 2px solid var(--focus-ring);
    outline-offset: 6px;
    border-radius: var(--radius-sm);
  }

  .accent {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-3);
    margin-top: var(--space-4);
  }

  .accent input[type='color'] {
    flex: none;
    width: 44px;
    height: 34px;
    padding: 3px;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius);
    background: var(--bg);
  }

  .accent input[type='text'] {
    width: 104px;
    font-family: var(--font-mono);
  }
</style>
