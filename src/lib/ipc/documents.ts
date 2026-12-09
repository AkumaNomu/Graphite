import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open, save } from "@tauri-apps/plugin-dialog";

import { invokeCommand } from "./client.ts";
import type {
  DocumentFileData,
  DocumentStatusCheck,
  LineEnding,
  PdfDocumentData,
  RecentDocumentEntry,
  RecoveryDraftRecord,
  SavedDocumentMeta,
  SaveDocumentRequest,
  StandaloneWindowRecord,
  WorkspaceTabRecord,
} from "./types.ts";

export function openDocumentFile(path: string): Promise<DocumentFileData> {
  return invokeCommand<DocumentFileData, { path: string }>(
    "open_document_file",
    { path },
  );
}

export function openPdfDocument(path: string): Promise<PdfDocumentData> {
  return invokeCommand<PdfDocumentData, { path: string }>("open_pdf_document", {
    path,
  });
}

export function openRelativeDocumentFile(
  baseDocPath: string,
  relativePath: string,
): Promise<DocumentFileData> {
  return invokeCommand<
    DocumentFileData,
    { baseDocPath: string; relativePath: string }
  >("open_relative_document_file", { baseDocPath, relativePath });
}

export function saveDocumentFile(
  request: SaveDocumentRequest,
): Promise<SavedDocumentMeta> {
  return invokeCommand<SavedDocumentMeta, { request: SaveDocumentRequest }>(
    "save_document_file",
    { request },
  );
}

export function checkDocumentFileStatus(
  path: string,
): Promise<DocumentStatusCheck> {
  return invokeCommand<DocumentStatusCheck, { path: string }>(
    "check_document_file_status",
    { path },
  );
}

export function renameDocumentFile(
  oldPath: string,
  newPath: string,
): Promise<string> {
  return invokeCommand<string, { oldPath: string; newPath: string }>(
    "rename_document_file",
    { oldPath, newPath },
  );
}

export function revealDocumentInExplorer(path: string): Promise<void> {
  return invokeCommand<void, { path: string }>("reveal_document_in_explorer", {
    path,
  });
}

export function openDocumentExternally(path: string): Promise<void> {
  return invokeCommand<void, { path: string }>("open_document_externally", {
    path,
  });
}

export function readDocumentAsset(
  baseDocPath: string,
  relativePath: string,
): Promise<string> {
  return invokeCommand<string, { baseDocPath: string; relativePath: string }>(
    "read_document_asset",
    { baseDocPath, relativePath },
  );
}

export function listRecentDocuments(
  limit?: number,
): Promise<RecentDocumentEntry[]> {
  return invokeCommand<RecentDocumentEntry[], { limit?: number }>(
    "list_recent_documents",
    limit === undefined ? undefined : { limit },
  );
}

export function loadWorkspaceSession(): Promise<WorkspaceTabRecord[]> {
  return invokeCommand<WorkspaceTabRecord[]>("load_workspace_session");
}

export function saveWorkspaceSession(
  tabs: readonly WorkspaceTabRecord[],
): Promise<void> {
  return invokeCommand<void, { tabs: readonly WorkspaceTabRecord[] }>(
    "save_workspace_session",
    { tabs },
  );
}

export function saveRecoveryDraft(payload: {
  readonly tabId: string;
  readonly path: string | null;
  readonly title: string;
  readonly content: string;
  readonly lineEnding: LineEnding;
  readonly hasBom: boolean;
}): Promise<void> {
  return invokeCommand<void, typeof payload>("save_recovery_draft", payload);
}

export function deleteRecoveryDraft(tabId: string): Promise<void> {
  return invokeCommand<void, { tabId: string }>("delete_recovery_draft", {
    tabId,
  });
}

export function listRecoveryDrafts(): Promise<RecoveryDraftRecord[]> {
  return invokeCommand<RecoveryDraftRecord[]>("list_recovery_drafts");
}

export function openStandaloneViewer(
  docPath: string,
  alwaysOnTop?: boolean,
): Promise<StandaloneWindowRecord> {
  return invokeCommand<
    StandaloneWindowRecord,
    { docPath: string; alwaysOnTop?: boolean }
  >(
    "open_standalone_viewer",
    alwaysOnTop === undefined ? { docPath } : { docPath, alwaysOnTop },
  );
}

export function getStandaloneWindowConfig(
  windowId: string,
): Promise<StandaloneWindowRecord> {
  return invokeCommand<StandaloneWindowRecord, { windowId: string }>(
    "get_standalone_window_config",
    { windowId },
  );
}

export function closeStandaloneViewerRecord(windowId: string): Promise<void> {
  return invokeCommand<void, { windowId: string }>(
    "close_standalone_viewer_record",
    { windowId },
  );
}

const DOCUMENT_DIALOG_FILTERS = [
  {
    name: "Documents & Text",
    extensions: [
      "md",
      "mdx",
      "markdown",
      "txt",
      "json",
      "yaml",
      "yml",
      "toml",
      "ts",
      "js",
      "rs",
      "py",
      "sql",
      "css",
      "html",
      "pdf",
    ],
  },
  { name: "All Files", extensions: ["*"] },
];

export async function pickOpenDocumentPaths(): Promise<string[]> {
  const result = await open({
    multiple: true,
    directory: false,
    filters: DOCUMENT_DIALOG_FILTERS,
  });
  if (!result) return [];
  return Array.isArray(result) ? result : [result];
}

export async function pickSaveDocumentPath(
  defaultPath?: string,
): Promise<string | null> {
  return save({
    ...(defaultPath ? { defaultPath } : {}),
    filters: [
      { name: "Markdown / MDX", extensions: ["mdx", "md", "markdown"] },
      {
        name: "Text & Code",
        extensions: ["txt", "json", "ts", "js", "rs", "py"],
      },
      { name: "All Files", extensions: ["*"] },
    ],
  });
}

export async function listenFileDrops(
  onDropPaths: (paths: readonly string[]) => void,
): Promise<() => void> {
  try {
    const unlisten = await getCurrentWebview().onDragDropEvent((event) => {
      if (event.payload.type === "drop" && event.payload.paths.length > 0) {
        onDropPaths(event.payload.paths);
      }
    });
    return unlisten;
  } catch {
    return () => {};
  }
}
