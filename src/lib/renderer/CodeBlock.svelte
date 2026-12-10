<script lang="ts">
  import Icon from "../../components/Icon.svelte";
  import { escapeHtml, highlightCodeLines } from "./code.ts";
  import type { CodeBlockSpec } from "./types.ts";

  interface Props {
    spec: CodeBlockSpec;
  }

  let { spec }: Props = $props();

  let copied = $state(false);
  let wrapLines = $state(false);
  let showLineNumbers = $state(true);
  let userCollapsed = $state<boolean | null>(null);
  let highlightedLines = $state<readonly string[] | null>(null);

  const collapsed = $derived(userCollapsed ?? spec.collapsible);
  const languageLabel = $derived.by(() => {
    const labels: Record<string, string> = {
      ts: "TypeScript",
      typescript: "TypeScript",
      js: "JavaScript",
      javascript: "JavaScript",
      py: "Python",
      rs: "Rust",
      md: "Markdown",
      json: "JSON",
      css: "CSS",
      html: "HTML",
      sh: "Shell",
      bash: "Shell",
    };
    return labels[spec.language.toLowerCase()] ?? spec.language;
  });
  const rawLines = $derived(spec.code.split("\n"));
  const highlightSet = $derived(new Set(spec.highlightLines));

  function detectThemeMode(): "light" | "dark" {
    if (typeof document !== "undefined") {
      const resolved = document.documentElement.dataset.resolvedTheme;
      if (resolved === "dark" || resolved === "light") {
        return resolved;
      }
    }
    if (
      typeof window !== "undefined" &&
      window.matchMedia?.("(prefers-color-scheme: dark)").matches
    ) {
      return "dark";
    }
    return "light";
  }

  $effect(() => {
    let cancelled = false;
    const themeMode = detectThemeMode();
    void highlightCodeLines(spec.code, spec.language, themeMode).then(
      (lines) => {
        if (!cancelled) {
          highlightedLines = lines;
        }
      },
    );
    return () => {
      cancelled = true;
    };
  });

  async function copyCode(): Promise<void> {
    try {
      await navigator.clipboard.writeText(spec.code);
      copied = true;
      setTimeout(() => {
        copied = false;
      }, 2000);
    } catch {
      copied = false;
    }
  }
</script>

<div class="code-card">
  <div class="code-header">
    <div class="code-meta">
      <span class="code-lang">{languageLabel}</span>
      {#if spec.filename}
        <span class="code-filename">{spec.filename}</span>
      {/if}
      <span class="code-lines-count">{spec.lineCount} lines</span>
    </div>

    <div class="code-actions">
      <button
        type="button"
        class="code-btn"
        onclick={() => (showLineNumbers = !showLineNumbers)}
      >
        {showLineNumbers ? "Hide #" : "Show #"}
      </button>
      <button
        type="button"
        class="code-btn"
        onclick={() => (wrapLines = !wrapLines)}
      >
        {wrapLines ? "No wrap" : "Wrap"}
      </button>
      {#if spec.collapsible}
        <button
          type="button"
          class="code-btn"
          onclick={() => (userCollapsed = !collapsed)}
        >
          {collapsed ? "Expand" : "Collapse"}
        </button>
      {/if}
      <button type="button" class="code-btn" onclick={() => void copyCode()}>
        {#if copied}
          <Icon name="check" size={12} /> Copied
        {:else}
          Copy
        {/if}
      </button>
    </div>
  </div>

  {#if !collapsed}
    <div class="code-scroll" class:is-wrapped={wrapLines}>
      <pre class="code-pre"><code
          >{#each rawLines as line, idx (idx)}{@const lineNo = idx + 1}<span
              class="code-line"
              class:is-highlighted={highlightSet.has(lineNo)}
              >{#if showLineNumbers}<span class="line-no" aria-hidden="true"
                  >{lineNo}</span
                >{/if}<span class="line-content"
                >{@html highlightedLines?.[idx] ??
                  (line === "" ? " " : escapeHtml(line))}</span
              ></span
            >{"\n"}{/each}</code
        ></pre>
    </div>
  {:else}
    <button
      type="button"
      class="code-collapsed-banner"
      onclick={() => (userCollapsed = false)}
    >
      Show all {spec.lineCount} lines
    </button>
  {/if}
</div>

<style>
  .code-card {
    margin: var(--space-4) 0;
    border: var(--border-subtle);
    border-radius: var(--radius-md);
    background-color: var(--color-bg-surface);
    overflow: hidden;
  }

  .code-header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
    background-color: #181b22;
    border-bottom: 1px solid #343945;
  }

  .code-meta {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    font-size: var(--text-xs);
  }

  .code-lang {
    font-family: var(--font-sans);
    font-weight: var(--weight-semibold);
    color: var(--color-text-primary);
  }

  .code-filename {
    font-family: var(--font-mono);
    color: var(--color-text-secondary);
  }

  .code-lines-count {
    color: var(--color-text-muted);
  }

  .code-actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
  }

  .code-btn {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
    padding: 0.15rem var(--space-2);
    border: var(--border-subtle);
    border-radius: var(--radius-sm);
    background-color: var(--color-bg-elevated);
    color: var(--color-text-secondary);
    font-size: var(--text-xs);
  }

  .code-btn:hover {
    color: var(--color-text-primary);
    background-color: var(--color-bg-canvas);
  }

  .code-scroll {
    overflow-x: auto;
    padding: var(--space-3) 0;
  }

  .code-pre {
    margin: 0;
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    line-height: 1.55;
  }

  .code-scroll.is-wrapped .code-pre {
    white-space: pre-wrap;
    word-break: break-word;
  }

  .code-line {
    display: inline-flex;
    width: 100%;
    padding: 0 var(--space-3);
  }

  .code-line.is-highlighted {
    background-color: var(--color-status-warning-bg);
  }

  .line-no {
    display: inline-block;
    min-width: 2.25rem;
    padding-right: var(--space-3);
    text-align: right;
    color: var(--color-text-muted);
    user-select: none;
    flex-shrink: 0;
  }

  .line-content {
    flex: 1;
    min-width: 0;
  }

  .code-collapsed-banner {
    width: 100%;
    padding: var(--space-3);
    border: none;
    background: transparent;
    color: var(--color-accent);
    font-size: var(--text-xs);
    text-align: center;
  }

  .code-collapsed-banner:hover {
    background-color: var(--color-bg-subtle);
  }
</style>
