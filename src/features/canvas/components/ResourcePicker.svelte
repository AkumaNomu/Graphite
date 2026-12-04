<script lang="ts">
  import {
    filterResourcePickerOptions,
    type ResourcePickerOption,
  } from "./resourcePickerCore.ts";

  interface Props {
    id: string;
    label: string;
    options: readonly ResourcePickerOption[];
    value: string;
    placeholder?: string;
    allowClear?: boolean;
    onChange: (value: string) => void;
  }

  let {
    id,
    label,
    options,
    value,
    placeholder = "Search resources…",
    allowClear = false,
    onChange,
  }: Props = $props();
  let open = $state(false);
  let query = $state("");
  let activeIndex = $state(0);
  const selected = $derived(
    options.find((option) => option.identity === value),
  );
  const results = $derived(filterResourcePickerOptions(options, query));

  function showOptions(): void {
    open = true;
    query = "";
    activeIndex = 0;
  }

  function choose(next: string): void {
    onChange(next);
    query = "";
    open = false;
  }

  function handleKeydown(event: KeyboardEvent): void {
    if (event.key === "ArrowDown") {
      event.preventDefault();
      if (!open) showOptions();
      else activeIndex = Math.min(activeIndex + 1, results.length - 1);
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      if (!open) showOptions();
      else activeIndex = Math.max(activeIndex - 1, 0);
    } else if (event.key === "Enter" && open && results[activeIndex]) {
      event.preventDefault();
      choose(results[activeIndex]!.identity);
    } else if (event.key === "Escape" && open) {
      event.preventDefault();
      open = false;
      query = "";
    }
  }
</script>

<div
  class="resource-picker"
  onfocusout={(event) => {
    if (!event.currentTarget.contains(event.relatedTarget as Node | null)) {
      open = false;
      query = "";
    }
  }}
>
  <input
    {id}
    type="search"
    role="combobox"
    aria-label={label}
    aria-autocomplete="list"
    aria-expanded={open}
    aria-controls={open ? `${id}-options` : undefined}
    aria-activedescendant={open && results[activeIndex]
      ? `${id}-option-${activeIndex}`
      : undefined}
    value={open
      ? query
      : (selected?.name ?? (value ? `Missing · ${value}` : ""))}
    {placeholder}
    onfocus={showOptions}
    oninput={(event) => {
      query = event.currentTarget.value;
      activeIndex = 0;
      open = true;
    }}
    onkeydown={handleKeydown}
  />
  {#if allowClear && value}
    <button
      type="button"
      class="clear-picker"
      aria-label={`Clear ${label.toLowerCase()}`}
      onclick={() => choose("")}>×</button
    >
  {/if}
  {#if open}
    <div class="resource-picker-options" role="listbox" id={`${id}-options`}>
      {#if results.length}
        {#each results as option, index (option.identity)}
          <button
            type="button"
            role="option"
            id={`${id}-option-${index}`}
            aria-selected={option.identity === value}
            class:active={index === activeIndex}
            onpointerdown={(event) => event.preventDefault()}
            onclick={() => choose(option.identity)}
          >
            <span>{option.name}</span>
            <small>{option.kind}</small>
          </button>
        {/each}
      {:else}
        <p role="status">No matching resources.</p>
      {/if}
    </div>
  {/if}
</div>

<style>
  .resource-picker {
    position: relative;
    display: flex;
    min-width: 130px;
    flex: 1 1 150px;
  }
  .resource-picker input {
    min-width: 0;
    width: 100%;
    padding: 5px 8px;
    border: 1px solid var(--color-border-subtle, #29292c);
    border-radius: 5px;
    background: var(--color-surface, #111112);
    color: var(--color-text-primary, #eaeaea);
    font: inherit;
    font-size: 12px;
  }
  .resource-picker input:focus-visible,
  .clear-picker:focus-visible,
  .resource-picker-options button:focus-visible {
    outline: 2px solid var(--color-accent, #d94b64);
    outline-offset: 2px;
  }
  .clear-picker {
    position: absolute;
    top: 50%;
    right: 4px;
    width: 23px;
    height: 23px;
    transform: translateY(-50%);
    border: 0;
    background: transparent;
    color: var(--color-text-secondary, #9a9a9f);
    cursor: pointer;
  }
  .resource-picker-options {
    position: absolute;
    z-index: 30;
    top: calc(100% + 4px);
    left: 0;
    display: grid;
    max-height: 240px;
    min-width: 100%;
    overflow: auto;
    padding: 4px;
    border: 1px solid var(--color-border-subtle, #29292c);
    border-radius: 6px;
    background: var(--color-surface-elevated, #181819);
    box-shadow: 0 8px 24px #0009;
  }
  .resource-picker-options button {
    display: grid;
    gap: 2px;
    padding: 7px 8px;
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: var(--color-text-primary, #eaeaea);
    text-align: left;
    cursor: pointer;
  }
  .resource-picker-options button:hover,
  .resource-picker-options button.active,
  .resource-picker-options button[aria-selected="true"] {
    background: var(--color-hover, #202022);
  }
  .resource-picker-options small,
  .resource-picker-options p {
    margin: 0;
    color: var(--color-text-secondary, #9a9a9f);
    font-size: 11px;
  }
</style>
