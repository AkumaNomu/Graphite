<script lang="ts">
  import { onMount } from "svelte";
  import PseudocodePanel from "../../components/algorithms/PseudocodePanel.svelte";
  import TracePlayerControls from "../../components/algorithms/TracePlayerControls.svelte";
  import TraceVisualizer from "../../components/algorithms/TraceVisualizer.svelte";
  import {
    computeStepIntervalMs,
    jumpToFirst,
    jumpToLast,
    runAlgorithmTrace,
    stepBackward,
    stepForward,
    validateTraceDocument,
    type AlgorithmExecutionTrace,
  } from "../algorithms/index.ts";
  import { exportDiagramToMermaid } from "../diagrams/mermaidCodec.ts";
  import type { DiagramSpec } from "../diagrams/types.ts";
  import { sanitizeSvgMarkup } from "../templates/escaping.ts";
  import {
    VISUALIZATION_PRESETS,
    computeVisualization,
    renderPlotToSvg,
  } from "../visualizations/index.ts";
  import MathBlock from "./MathBlock.svelte";
  import MermaidBlock from "./MermaidBlock.svelte";
  import type { AssetResolver } from "./types.ts";
  import type { WorkspaceVizBlockSpec } from "./vizBlock.ts";

  interface Props {
    spec: WorkspaceVizBlockSpec;
    basePath?: string;
    assetResolver?: AssetResolver;
  }

  let { spec, basePath, assetResolver }: Props = $props();

  let hostEl = $state<HTMLElement | null>(null);
  let activated = $state(false);
  let playbackIndex = $state(0);
  let playing = $state(false);
  let speed = $state(1);

  function blockLabel(kind: string): string {
    switch (kind) {
      case "plot": return "Chart";
      case "algorithm":
      case "trace": return "Algorithm playback";
      case "mermaid":
      case "diagram": return "Diagram";
      case "math": return "Equation";
      default: return "Interactive block";
    }
  }

  let loadedSidecar = $state<unknown>(null);
  let sidecarStatus = $state<"idle" | "loading" | "ready" | "error">("idle");
  let sidecarError = $state<string | null>(null);

  onMount(() => {
    if (typeof IntersectionObserver === "undefined" || !hostEl) {
      activated = true;
      return;
    }
    const io = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting)) {
          activated = true;
          io.disconnect();
        }
      },
      { rootMargin: "180px" },
    );
    io.observe(hostEl);
    return () => io.disconnect();
  });

  $effect(() => {
    const payload = spec.parsed;
    if (!activated || !payload?.sidecarPath || payload.spec !== undefined) {
      return;
    }
    if (!assetResolver) {
      sidecarStatus = "error";
      sidecarError = `Cannot resolve sidecar "${payload.sidecarPath}" without a saved document base path.`;
      return;
    }
    let cancelled = false;
    sidecarStatus = "loading";
    sidecarError = null;
    void Promise.resolve(assetResolver(payload.sidecarPath, basePath))
      .then((res) => {
        if (cancelled) return;
        if (!res) {
          sidecarStatus = "error";
          sidecarError = `Missing or inaccessible sidecar file: ${payload.sidecarPath}`;
          return;
        }
        try {
          loadedSidecar = JSON.parse(res);
          sidecarStatus = "ready";
        } catch (err) {
          sidecarStatus = "error";
          sidecarError =
            err instanceof Error
              ? `Invalid sidecar JSON: ${err.message}`
              : "Invalid sidecar JSON.";
        }
      })
      .catch((err) => {
        if (cancelled) return;
        sidecarStatus = "error";
        sidecarError = err instanceof Error ? err.message : String(err);
      });

    return () => {
      cancelled = true;
    };
  });

  const effectiveSpec = $derived(
    spec.parsed?.spec !== undefined ? spec.parsed.spec : loadedSidecar,
  );

  const traceModel = $derived.by<{
    trace?: AlgorithmExecutionTrace;
    error?: string;
  }>(() => {
    const payload = spec.parsed;
    if (!activated || !payload) return {};
    if (payload.kind === "algorithm") {
      if (!effectiveSpec || typeof effectiveSpec !== "object") {
        return { error: "Algorithm block spec is missing or loading." };
      }
      const obj = effectiveSpec as {
        algorithmId?: unknown;
        params?: Record<string, string | number | boolean>;
      };
      if (typeof obj.algorithmId !== "string") {
        return { error: "Algorithm block requires spec.algorithmId." };
      }
      try {
        return {
          trace: runAlgorithmTrace(obj.algorithmId, obj.params ?? {}),
        };
      } catch (err) {
        return { error: err instanceof Error ? err.message : String(err) };
      }
    }
    if (payload.kind === "trace") {
      if (!effectiveSpec) return { error: "Trace spec is missing." };
      const res = validateTraceDocument(effectiveSpec);
      if (!res.ok || !res.trace) {
        return { error: res.errors.join("; ") };
      }
      return { trace: res.trace };
    }
    return {};
  });

  const plotSvgUri = $derived.by<{ uri?: string; error?: string }>(() => {
    const payload = spec.parsed;
    if (!activated || payload?.kind !== "plot") return {};
    if (!effectiveSpec || typeof effectiveSpec !== "object") {
      return { error: "Plot block requires spec object." };
    }
    const obj = effectiveSpec as {
      presetId?: unknown;
      params?: Record<string, unknown>;
    };
    if (typeof obj.presetId !== "string") {
      return { error: "Plot block requires spec.presetId." };
    }
    try {
      const preset = VISUALIZATION_PRESETS.find((p) => p.id === obj.presetId);
      if (!preset) {
        return { error: `Unknown visualization preset "${obj.presetId}".` };
      }
      const computed = computeVisualization(preset, {
        ...preset.defaultParams,
        ...(obj.params ?? {}),
      });
      const svg = sanitizeSvgMarkup(renderPlotToSvg(computed, "dark"));
      return {
        uri: `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`,
      };
    } catch (err) {
      return { error: err instanceof Error ? err.message : String(err) };
    }
  });

  const mermaidSource = $derived.by<string | null>(() => {
    const payload = spec.parsed;
    if (!activated || !payload || !effectiveSpec) return null;
    if (payload.kind === "mermaid" && typeof effectiveSpec === "object") {
      const src = (effectiveSpec as { source?: unknown }).source;
      return typeof src === "string" ? src : null;
    }
    if (payload.kind === "diagram" && typeof effectiveSpec === "object") {
      try {
        return exportDiagramToMermaid(effectiveSpec as DiagramSpec).source;
      } catch {
        return null;
      }
    }
    return null;
  });

  const latexTex = $derived.by<string | null>(() => {
    const payload = spec.parsed;
    if (
      !activated ||
      payload?.kind !== "latex" ||
      !effectiveSpec ||
      typeof effectiveSpec !== "object"
    ) {
      return null;
    }
    const tex = (effectiveSpec as { tex?: unknown }).tex;
    return typeof tex === "string" ? tex : null;
  });

  $effect(() => {
    if (!playing || !traceModel.trace) return;
    if (playbackIndex >= traceModel.trace.events.length - 1) {
      playing = false;
      return;
    }
    const timer = setInterval(() => {
      if (!traceModel.trace) return;
      if (playbackIndex >= traceModel.trace.events.length - 1) {
        playing = false;
      } else {
        playbackIndex = stepForward(
          playbackIndex,
          traceModel.trace.events.length,
        );
      }
    }, computeStepIntervalMs(speed));
    return () => clearInterval(timer);
  });
</script>

<div class="viz-embed" bind:this={hostEl}>
  {#if spec.error}
    <div class="embed-error" role="alert">
      <strong>Invalid workspace-viz block:</strong>
      {spec.error}
    </div>
  {:else if spec.parsed}
    {@const payload = spec.parsed}
    <header class="embed-head">
      <span class="embed-title">
        {payload.title ?? blockLabel(payload.kind)}
      </span>
      <span class="embed-badge">
        {payload.kind} · rev {payload.revision}
      </span>
    </header>

    {#if !activated}
      <div class="lazy-placeholder">
        <span class="skeleton-label">{blockLabel(payload.kind)} loading</span>
        <button
          type="button"
          class="activate-btn"
          onclick={() => (activated = true)}
        >
          Activate Block
        </button>
      </div>
    {:else if sidecarStatus === "loading"}
      <div class="embed-muted">Loading sidecar {payload.sidecarPath}…</div>
    {:else if sidecarError}
      <div class="embed-error" role="alert">{sidecarError}</div>
    {:else if payload.kind === "algorithm" || payload.kind === "trace"}
      {#if traceModel.error}
        <div class="embed-error" role="alert">{traceModel.error}</div>
      {:else if traceModel.trace}
        {@const t = traceModel.trace}
        {@const evt = t.events[Math.min(playbackIndex, t.events.length - 1)]}
        {#if evt}
          <TracePlayerControls
            currentIndex={playbackIndex}
            totalSteps={t.events.length}
            {playing}
            {speed}
            origin={t.origin}
            currentKind={evt.kind}
            truncated={t.truncated}
            onFirst={() => {
              playing = false;
              playbackIndex = jumpToFirst();
            }}
            onPrev={() => {
              playing = false;
              playbackIndex = stepBackward(playbackIndex, t.events.length);
            }}
            onTogglePlay={() => (playing = !playing)}
            onNext={() => {
              playing = false;
              playbackIndex = stepForward(playbackIndex, t.events.length);
            }}
            onLast={() => {
              playing = false;
              playbackIndex = jumpToLast(t.events.length);
            }}
            onScrub={(idx) => {
              playing = false;
              playbackIndex = idx;
            }}
            onChangeSpeed={(sp) => (speed = sp)}
          />
          <TraceVisualizer snapshot={evt.snapshot} compact={true} />
          <PseudocodePanel
            pseudocode={t.pseudocode}
            activeLineId={evt.lineId}
            explanation={evt.explanation}
          />
        {:else}
          <div class="embed-muted">No playback steps are available.</div>
        {/if}
      {/if}
    {:else if payload.kind === "plot"}
      {#if plotSvgUri.error}
        <div class="embed-error" role="alert">{plotSvgUri.error}</div>
      {:else if plotSvgUri.uri}
        <img
          class="plot-img"
          src={plotSvgUri.uri}
          alt={payload.title ?? payload.specId}
        />
      {/if}
    {:else if mermaidSource}
      <MermaidBlock spec={{ id: spec.id, source: mermaidSource }} />
    {:else if latexTex}
      <MathBlock spec={{ id: spec.id, tex: latexTex, displayMode: true }} />
    {:else}
      <div class="embed-error" role="alert">
        Block payload could not be rendered for kind "{payload.kind}".
      </div>
    {/if}
  {/if}
</div>

<style>
  .viz-embed {
    margin: 14px 0;
    padding: 10px 12px;
    border: 1px solid var(--color-border);
    border-radius: var(--radius-md);
    background: var(--color-surface);
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .embed-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
    border-bottom: 1px solid var(--color-border);
    padding-bottom: 6px;
  }

  .embed-title {
    font-weight: 600;
    font-size: 0.88rem;
  }

  .embed-badge {
    font-family: var(--font-mono);
    font-size: 0.72rem;
    color: var(--color-text-muted);
    background: var(--color-surface-raised);
    border: 1px solid var(--color-border);
    border-radius: 999px;
    padding: 2px 8px;
  }

  .lazy-placeholder {
    display: flex;
    justify-content: space-between;
    align-items: center;
    font-size: 0.82rem;
    color: var(--color-text-muted);
    padding: 6px 0;
  }

  .skeleton-label::before {
    content: "";
    display: inline-block;
    width: 4rem;
    height: 0.65rem;
    margin-right: 0.6rem;
    border-radius: 999px;
    background: var(--color-surface-raised);
    vertical-align: middle;
  }

  .activate-btn {
    padding: 4px 10px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--color-border);
    background: var(--color-surface-raised);
    color: var(--color-text);
    cursor: pointer;
    font-size: 0.78rem;
  }

  .plot-img {
    max-width: 100%;
    height: auto;
    display: block;
    margin: 0 auto;
    border-radius: var(--radius-sm);
  }

  .embed-error {
    padding: 8px 10px;
    border-radius: var(--radius-sm);
    background: #fee2e2;
    color: #991b1b;
    font-size: 0.8rem;
  }

  .embed-muted {
    font-size: 0.8rem;
    color: var(--color-text-muted);
  }
</style>
