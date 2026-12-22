<script lang="ts">
  let { label, checked, onchange }: { label: string; checked: boolean; onchange: (on: boolean) => void } = $props()
</script>

<label class="switch">
  <input
    type="checkbox"
    role="switch"
    aria-label={label}
    {checked}
    onchange={(e) => onchange(e.currentTarget.checked)}
  />
  <span class="track"><span class="on"></span><span class="thumb"></span></span>
</label>

<style>
  .switch {
    position: relative;
    display: block;
    width: 38px;
    height: 22px;
  }

  input {
    position: absolute;
    inset: 0;
    z-index: 1;
    margin: 0;
    opacity: 0;
  }

  .track,
  .on {
    position: absolute;
    inset: 0;
    border-radius: var(--radius-full);
  }

  .track {
    background: var(--border-strong);
  }

  /* Цвет меняется проявлением слоя, а не анимацией background. */
  .on {
    background: var(--accent);
    opacity: 0;
    transition: opacity var(--duration) var(--ease);
  }

  .thumb {
    position: absolute;
    top: 2px;
    left: 2px;
    width: 18px;
    height: 18px;
    border-radius: var(--radius-full);
    background: var(--text);
    box-shadow: var(--shadow-sm);
    transition: transform var(--duration) var(--ease);
  }

  input:checked + .track .on {
    opacity: 1;
  }

  input:checked + .track .thumb {
    background: var(--on-accent);
    transform: translateX(16px);
  }

  input:focus-visible + .track {
    outline: 2px solid var(--focus-ring);
    outline-offset: 2px;
  }
</style>
