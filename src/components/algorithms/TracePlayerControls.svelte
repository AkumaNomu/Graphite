<script lang="ts">
  import Button from "../Button.svelte";
  import { PLAYBACK_SPEEDS } from "../../lib/algorithms/playbackCore.ts";
  import type {
    AlgorithmOrigin,
    TraceEventKind,
  } from "../../lib/algorithms/types.ts";

  interface Props {
    currentIndex: number;
    totalSteps: number;
    playing: boolean;
    speed: number;
    origin: AlgorithmOrigin;
    currentKind?: TraceEventKind | undefined;
    truncated?: boolean | undefined;
    onFirst: () => void;
    onPrev: () => void;
    onTogglePlay: () => void;
    onNext: () => void;
    onLast: () => void;
    onScrub: (index: number) => void;
    onChangeSpeed: (speed: number) => void;
    onNextMilestone?: () => void;
  }

  let {
    currentIndex,
    totalSteps,
    playing,
    speed,
    origin,
    currentKind,
    truncated = false,
    onFirst,
    onPrev,
    onTogglePlay,
    onNext,
    onLast,
    onScrub,
    onChangeSpeed,
    onNextMilestone,
  }: Props = $props();
</script>

<div class="player-bar" role="region" aria-label="Trace playback controls">
  <div class="controls-row">
    <div class="transport">
      <Button
        variant="secondary"
        size="sm"
        onclick={onFirst}
        disabled={currentIndex <= 0}
      >
        |&lt;
      </Button>
      <Button
        variant="secondary"
        size="sm"
        onclick={onPrev}
        disabled={currentIndex <= 0}
      >
        Back
      </Button>
      <Button
        variant="primary"
        size="sm"
        onclick={onTogglePlay}
        disabled={totalSteps <= 1}
      >
        {playing ? "Pause" : "Play"}
      </Button>
      <Button
        variant="secondary"
        size="sm"
        onclick={onNext}
        disabled={currentIndex >= totalSteps - 1}
      >
        Step
      </Button>
      <Button
        variant="secondary"
        size="sm"
        onclick={onLast}
        disabled={currentIndex >= totalSteps - 1}
      >
        &gt;|
      </Button>
      {#if onNextMilestone}
        <Button
          variant="ghost"
          size="sm"
          onclick={onNextMilestone}
          disabled={currentIndex >= totalSteps - 1}
        >
          Next Key Event
        </Button>
      {/if}
    </div>

    <div class="meta-group">
      <label class="speed-label">
        Speed
        <select
          value={String(speed)}
          onchange={(e) =>
            onChangeSpeed(Number((e.currentTarget as HTMLSelectElement).value))}
        >
          {#each PLAYBACK_SPEEDS as sp (sp)}
            <option value={String(sp)}>{sp}x</option>
          {/each}
        </select>
      </label>

      <span class="step-counter">
        Step {totalSteps === 0 ? 0 : currentIndex + 1} / {totalSteps}
      </span>

      {#if currentKind}
        <span class="kind-pill">{currentKind}</span>
      {/if}

      <span
        class="origin-pill"
        class:authored={origin === "authored_demonstration"}
      >
        {origin === "verified_algorithm"
          ? "Verified Trace"
          : "Authored Demonstration"}
      </span>

      {#if truncated}
        <span class="warn-pill">Truncated</span>
      {/if}
    </div>
  </div>

  <input
    type="range"
    class="scrubber"
    aria-label="Step scrubber"
    min={0}
    max={Math.max(0, totalSteps - 1)}
    value={currentIndex}
    oninput={(e) =>
      onScrub(Number((e.currentTarget as HTMLInputElement).value))}
  />
</div>

<style>
  .player-bar {
    background: var(--color-surface);
    border: 1px solid var(--color-border);
    border-radius: var(--radius-md);
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .controls-row {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
  }

  .transport,
  .meta-group {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }

  .speed-label {
    font-size: 0.78rem;
    color: var(--color-text-muted);
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }

  .speed-label select {
    background: var(--color-surface-raised);
    color: var(--color-text);
    border: 1px solid var(--color-border);
    border-radius: 4px;
    padding: 3px 6px;
    font-size: 0.78rem;
  }

  .step-counter {
    font-family: var(--font-mono);
    font-size: 0.78rem;
    padding: 2px 6px;
    border-radius: 4px;
    background: var(--color-surface-raised);
  }

  .kind-pill,
  .origin-pill,
  .warn-pill {
    font-size: 0.72rem;
    font-weight: 600;
    padding: 2px 7px;
    border-radius: 999px;
    border: 1px solid var(--color-border);
  }

  .origin-pill {
    background: #dcfce7;
    color: #166534;
    border-color: #86efac;
  }

  .origin-pill.authored {
    background: #fef3c7;
    color: #92400e;
    border-color: #fcd34d;
  }

  .warn-pill {
    background: #fee2e2;
    color: #991b1b;
    border-color: #fca5a5;
  }

  .scrubber {
    width: 100%;
    cursor: pointer;
  }
</style>
