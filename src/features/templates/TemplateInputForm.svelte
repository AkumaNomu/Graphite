<script lang="ts">
  import Button from "../../components/Button.svelte";
  import type { TemplateInputField } from "../../lib/templates/types.ts";

  interface Props {
    fields: readonly TemplateInputField[];
    values: Readonly<Record<string, unknown>>;
    fieldErrors?: Readonly<Record<string, string>>;
    onChange: (key: string, value: unknown) => void;
  }

  let { fields, values, fieldErrors = {}, onChange }: Props = $props();

  function addListItem(field: TemplateInputField): void {
    const current = Array.isArray(values[field.key])
      ? [...(values[field.key] as unknown[])]
      : [];
    current.push(field.itemType === "number" ? 0 : "");
    onChange(field.key, current);
  }

  function updateListItem(
    field: TemplateInputField,
    index: number,
    val: string,
  ): void {
    const current = Array.isArray(values[field.key])
      ? [...(values[field.key] as unknown[])]
      : [];
    current[index] = field.itemType === "number" ? Number(val) : val;
    onChange(field.key, current);
  }

  function removeListItem(field: TemplateInputField, index: number): void {
    const current = Array.isArray(values[field.key])
      ? [...(values[field.key] as unknown[])]
      : [];
    current.splice(index, 1);
    onChange(field.key, current);
  }

  function addTableRow(field: TemplateInputField): void {
    const current = Array.isArray(values[field.key])
      ? [...(values[field.key] as Array<Record<string, unknown>>)]
      : [];
    const blankRow: Record<string, unknown> = {};
    for (const col of field.columns ?? []) {
      blankRow[col.key] =
        col.type === "boolean" ? false : col.type === "number" ? 0 : "";
    }
    current.push(blankRow);
    onChange(field.key, current);
  }

  function updateTableCell(
    field: TemplateInputField,
    rowIdx: number,
    colKey: string,
    nextVal: unknown,
  ): void {
    const current = Array.isArray(values[field.key])
      ? (values[field.key] as Array<Record<string, unknown>>).map((r) => ({
          ...r,
        }))
      : [];
    const target = current[rowIdx];
    if (target) {
      target[colKey] = nextVal;
      onChange(field.key, current);
    }
  }

  function removeTableRow(field: TemplateInputField, rowIdx: number): void {
    const current = Array.isArray(values[field.key])
      ? [...(values[field.key] as Array<Record<string, unknown>>)]
      : [];
    current.splice(rowIdx, 1);
    onChange(field.key, current);
  }
</script>

<div class="input-form">
  {#each fields as field (field.key)}
    {@const err = fieldErrors[field.key]}
    <div class="field-block" class:has-error={Boolean(err)}>
      <div class="field-header">
        <label class="field-label" for={`tpl-in-${field.key}`}>
          {field.label}
          {#if field.required}<span class="req">*</span>{/if}
        </label>
        <code class="field-key">{field.key}</code>
      </div>

      {#if field.description}
        <p class="field-desc">{field.description}</p>
      {/if}

      {#if field.type === "text" || field.type === "asset_ref"}
        <input
          id={`tpl-in-${field.key}`}
          type="text"
          class="ctrl"
          value={String(values[field.key] ?? "")}
          placeholder={field.type === "asset_ref"
            ? "Relative path e.g. assets/diagram.png"
            : ""}
          oninput={(e) =>
            onChange(field.key, (e.target as HTMLInputElement).value)}
        />
      {:else if field.type === "multiline"}
        <textarea
          id={`tpl-in-${field.key}`}
          class="ctrl area"
          rows="3"
          value={String(values[field.key] ?? "")}
          oninput={(e) =>
            onChange(field.key, (e.target as HTMLTextAreaElement).value)}
        ></textarea>
      {:else if field.type === "number"}
        <input
          id={`tpl-in-${field.key}`}
          type="number"
          class="ctrl"
          step={field.step ?? (field.integer ? 1 : "any")}
          value={values[field.key] === undefined
            ? ""
            : Number(values[field.key])}
          oninput={(e) => {
            const raw = (e.target as HTMLInputElement).value;
            onChange(field.key, raw === "" ? undefined : Number(raw));
          }}
        />
      {:else if field.type === "boolean"}
        <label class="check-row">
          <input
            id={`tpl-in-${field.key}`}
            type="checkbox"
            checked={Boolean(values[field.key])}
            onchange={(e) =>
              onChange(field.key, (e.target as HTMLInputElement).checked)}
          />
          <span>Enabled</span>
        </label>
      {:else if field.type === "enum"}
        <select
          id={`tpl-in-${field.key}`}
          class="ctrl"
          value={String(values[field.key] ?? "")}
          onchange={(e) =>
            onChange(field.key, (e.target as HTMLSelectElement).value)}
        >
          {#each field.options ?? [] as opt (opt.value)}
            <option value={opt.value}>{opt.label}</option>
          {/each}
        </select>
      {:else if field.type === "color"}
        <div class="color-row">
          <input
            id={`tpl-in-${field.key}`}
            type="color"
            value={String(values[field.key] ?? "#2563eb")}
            onchange={(e) =>
              onChange(field.key, (e.target as HTMLInputElement).value)}
          />
          <input
            type="text"
            class="ctrl"
            aria-label={`${field.label} hex code`}
            value={String(values[field.key] ?? "#2563eb")}
            oninput={(e) =>
              onChange(field.key, (e.target as HTMLInputElement).value)}
          />
        </div>
      {:else if field.type === "list"}
        {@const items = Array.isArray(values[field.key])
          ? (values[field.key] as unknown[])
          : []}
        <div class="sub-list">
          {#each items as item, idx (idx)}
            <div class="sub-row">
              <input
                type={field.itemType === "number" ? "number" : "text"}
                class="ctrl"
                value={String(item ?? "")}
                oninput={(e) =>
                  updateListItem(
                    field,
                    idx,
                    (e.target as HTMLInputElement).value,
                  )}
              />
              <Button
                variant="ghost"
                size="sm"
                onclick={() => removeListItem(field, idx)}
              >
                ×
              </Button>
            </div>
          {/each}
          <Button
            variant="secondary"
            size="sm"
            onclick={() => addListItem(field)}
          >
            + Add Item
          </Button>
        </div>
      {:else if field.type === "record"}
        {@const rec =
          values[field.key] && typeof values[field.key] === "object"
            ? (values[field.key] as Record<string, unknown>)
            : {}}
        <div class="record-box">
          {#each field.fields ?? [] as sub (sub.key)}
            {@const subErr = fieldErrors[`${field.key}.${sub.key}`]}
            <div class="record-row">
              <label class="field-desc" for={`tpl-in-${field.key}-${sub.key}`}>
                {sub.label}
              </label>
              <input
                id={`tpl-in-${field.key}-${sub.key}`}
                type={sub.type === "number" ? "number" : "text"}
                class="ctrl"
                value={String(rec[sub.key] ?? "")}
                oninput={(e) =>
                  onChange(field.key, {
                    ...rec,
                    [sub.key]:
                      sub.type === "number"
                        ? Number((e.target as HTMLInputElement).value)
                        : (e.target as HTMLInputElement).value,
                  })}
              />
              {#if subErr}<span class="field-err">{subErr}</span>{/if}
            </div>
          {/each}
        </div>
      {:else if field.type === "table"}
        {@const rows = Array.isArray(values[field.key])
          ? (values[field.key] as Array<Record<string, unknown>>)
          : []}
        <div class="sub-list">
          {#each rows as row, rIdx (rIdx)}
            <div class="table-row-card">
              {#each field.columns ?? [] as col (col.key)}
                {#if col.type === "boolean"}
                  <label class="check-row">
                    <input
                      type="checkbox"
                      checked={Boolean(row[col.key])}
                      onchange={(e) =>
                        updateTableCell(
                          field,
                          rIdx,
                          col.key,
                          (e.target as HTMLInputElement).checked,
                        )}
                    />
                    <span>{col.label}</span>
                  </label>
                {:else}
                  <input
                    type={col.type === "number" ? "number" : "text"}
                    class="ctrl"
                    placeholder={col.label}
                    aria-label={`${col.label} row ${rIdx + 1}`}
                    value={String(row[col.key] ?? "")}
                    oninput={(e) =>
                      updateTableCell(
                        field,
                        rIdx,
                        col.key,
                        col.type === "number"
                          ? Number((e.target as HTMLInputElement).value)
                          : (e.target as HTMLInputElement).value,
                      )}
                  />
                {/if}
              {/each}
              <Button
                variant="ghost"
                size="sm"
                onclick={() => removeTableRow(field, rIdx)}
              >
                ×
              </Button>
            </div>
          {/each}
          <Button
            variant="secondary"
            size="sm"
            onclick={() => addTableRow(field)}
          >
            + Add Row
          </Button>
        </div>
      {/if}

      {#if err}
        <p class="field-err" role="alert">{err}</p>
      {/if}
    </div>
  {:else}
    <p class="field-desc">No input fields defined for this template.</p>
  {/each}
</div>

<style>
  .input-form {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .field-block {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    padding: var(--space-2);
    border: var(--border-subtle);
    border-radius: var(--radius-sm);
    background: var(--color-bg-canvas);
  }

  .field-block.has-error {
    border-color: var(--color-status-error);
  }

  .field-header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: var(--space-2);
  }

  .field-label {
    font-size: var(--text-xs);
    font-weight: var(--weight-semibold);
  }

  .req {
    color: var(--color-status-error);
  }

  .field-key {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    color: var(--color-text-muted);
  }

  .field-desc {
    margin: 0;
    font-size: var(--text-xs);
    color: var(--color-text-muted);
  }

  .ctrl {
    width: 100%;
    padding: var(--space-1) var(--space-2);
    border: var(--border-strong);
    border-radius: var(--radius-sm);
    background: var(--color-bg-surface);
    color: var(--color-text-primary);
    font: inherit;
    font-size: var(--text-xs);
  }

  .area {
    resize: vertical;
  }

  .check-row {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    font-size: var(--text-xs);
  }

  .color-row,
  .sub-row {
    display: flex;
    gap: var(--space-2);
    align-items: center;
  }

  .sub-list,
  .record-box,
  .record-row {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .table-row-card {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
    align-items: center;
  }

  .table-row-card .ctrl {
    flex: 1 1 6rem;
  }

  .field-err {
    margin: 0;
    font-size: var(--text-xs);
    color: var(--color-status-error);
  }
</style>
