<script lang="ts">
  interface Props {
    value: number;
    min: number;
    max: number;
    step?: number;
    label: string;
    onchange: (value: number) => void;
  }

  let {
    value = $bindable(),
    min,
    max,
    step = 1,
    label,
    onchange,
  }: Props = $props();

  const fill = $derived(`${((value - min) / (max - min)) * 100}%`);
</script>

<input
  class="settings-range"
  type="range"
  {min}
  {max}
  {step}
  bind:value
  aria-label={label}
  style={`--range-fill: ${fill}`}
  onchange={() => onchange(value)}
/>

<style>
  @property --range-fill {
    syntax: "<percentage>";
    inherits: false;
    initial-value: 0%;
  }

  .settings-range {
    width: min(100%, 180px);
    height: 26px;
    flex: 1;
    appearance: none;
    background: transparent;
    cursor: pointer;
  }

  .settings-range::-webkit-slider-runnable-track {
    height: 4px;
    border-radius: 999px;
    background: linear-gradient(
      to right,
      var(--color-accent) var(--range-fill),
      var(--color-border-strong-raw) var(--range-fill)
    );
    transition: --range-fill 70ms linear;
  }

  .settings-range::-moz-range-track {
    height: 4px;
    border-radius: 999px;
    background: var(--color-border-strong-raw);
  }

  .settings-range::-moz-range-progress {
    height: 4px;
    border-radius: 999px;
    background: var(--color-accent);
  }

  .settings-range::-webkit-slider-thumb {
    width: 14px;
    height: 14px;
    margin-top: -5px;
    appearance: none;
    border: 2px solid var(--color-bg-canvas);
    border-radius: 50%;
    background: var(--color-accent-hover);
    box-shadow: 0 0 0 1px var(--color-accent-hover);
  }

  .settings-range::-moz-range-thumb {
    width: 11px;
    height: 11px;
    border: 2px solid var(--color-bg-canvas);
    border-radius: 50%;
    background: var(--color-accent-hover);
    box-shadow: 0 0 0 1px var(--color-accent-hover);
  }

  .settings-range:focus-visible {
    outline: 2px solid var(--color-accent-hover);
    outline-offset: 3px;
    border-radius: 999px;
  }
</style>
