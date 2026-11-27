import { save } from "@tauri-apps/plugin-dialog";

import type { DiagramSpec } from "../diagrams/types.ts";
import { invokeCommand } from "./client.ts";

export interface DiagramRecoveryWarning {
  readonly filePath: string;
  readonly code: string;
  readonly message: string;
  readonly preservedCorruptedPath: string | null;
}

export interface DiagramListReport {
  readonly diagrams: readonly DiagramSpec[];
  readonly warnings: readonly DiagramRecoveryWarning[];
}

export function listSavedDiagrams(): Promise<DiagramListReport> {
  return invokeCommand<DiagramListReport>("list_diagrams");
}

export function saveDiagramSpec(record: DiagramSpec): Promise<DiagramSpec> {
  return invokeCommand<DiagramSpec, { record: DiagramSpec }>("save_diagram", {
    record,
  });
}

export function deleteSavedDiagram(id: string): Promise<void> {
  return invokeCommand<void, { id: string }>("delete_diagram", { id });
}

export async function exportDiagramFileWithDialog(
  defaultFileName: string,
  filterName: string,
  extensions: string[],
  bytes: Uint8Array,
): Promise<string | null> {
  const destination = await save({
    title: `Export ${filterName}`,
    defaultPath: defaultFileName,
    filters: [{ name: filterName, extensions }],
  });
  if (!destination) {
    return null;
  }
  return invokeCommand<string, { destination: string; bytes: number[] }>(
    "export_diagram_binary",
    { destination, bytes: Array.from(bytes) },
  );
}
