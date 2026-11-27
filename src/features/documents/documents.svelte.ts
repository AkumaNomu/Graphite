import {
  classifyError,
  type StructuredError,
} from "../../lib/errors/appError.ts";
import {
  checkDocumentFileStatus,
  deleteRecoveryDraft,
  listRecentDocuments,
  listRecoveryDrafts,
  listenFileDrops,
  loadWorkspaceSession,
  openDocumentExternally,
  openDocumentFile,
  openRelativeDocumentFile,
  openStandaloneViewer,
  pickOpenDocumentPaths,
  pickSaveDocumentPath,
  readDocumentAsset,
  renameDocumentFile,
  revealDocumentInExplorer,
  saveDocumentFile,
  saveRecoveryDraft,
  saveWorkspaceSession,
} from "../../lib/ipc/documents.ts";
import type {
  DocumentFileData,
  RecentDocumentEntry,
  RecoveryDraftRecord,
} from "../../lib/ipc/types.ts";
import type { OutlineHeading } from "../../lib/renderer/types.ts";
import {
  closeTabById,
  createUntitledTab,
  insertOrActivateTab,
  markTabSaved,
  reorderTabs,
  updateTabContent,
  updateTabMode,
  type ClosedTabSnapshot,
  type DocumentTab,
  type DocumentViewMode,
} from "./tabCore.ts";

let untitledCounter = 1;
let tabIdCounter = 1;

function nextTabId(): string {
  return `doc_tab_${Date.now().toString(36)}_${tabIdCounter++}`;
}

export function createDocumentsController() {
  let tabs = $state<DocumentTab[]>([]);
  let activeId = $state<string | null>(null);
  let recentDocuments = $state<RecentDocumentEntry[]>([]);
  let recentlyClosed = $state<ClosedTabSnapshot[]>([]);
  let outline = $state<readonly OutlineHeading[]>([]);
  let previewContent = $state<string>("");
  let error = $state<StructuredError | null>(null);
  let statusMessage = $state<string | null>(null);
  let loading = $state(false);
  let initialized = $state(false);

  let readingWidth = $state<"narrow" | "comfortable" | "wide">("comfortable");
  let showOutline = $state(true);
  let distractionFree = $state(false);
  let wordWrap = $state(true);
  let editorFontSize = $state(14);
  let pendingCloseTabId = $state<string | null>(null);

  let previewDebounce: ReturnType<typeof setTimeout> | null = null;
  let recoveryDebounce: ReturnType<typeof setTimeout> | null = null;
  let sessionDebounce: ReturnType<typeof setTimeout> | null = null;
  let unlistenDrops: (() => void) | null = null;

  const activeTab = $derived(tabs.find((t) => t.id === activeId) ?? null);
  const hasDirtyTabs = $derived(tabs.some((t) => t.dirty));

  function syncPreviewImmediate(content: string): void {
    if (previewDebounce !== null) {
      clearTimeout(previewDebounce);
      previewDebounce = null;
    }
    previewContent = content;
  }

  function schedulePreview(content: string): void {
    if (previewDebounce !== null) {
      clearTimeout(previewDebounce);
    }
    previewDebounce = setTimeout(() => {
      previewDebounce = null;
      previewContent = content;
    }, 180);
  }

  function scheduleSessionSave(): void {
    if (sessionDebounce !== null) {
      clearTimeout(sessionDebounce);
    }
    sessionDebounce = setTimeout(() => {
      sessionDebounce = null;
      const records = tabs.map((tab, index) => ({
        id: tab.id,
        path: tab.path,
        title: tab.title,
        mode: tab.mode,
        sortOrder: index,
        isActive: tab.id === activeId,
      }));
      void saveWorkspaceSession(records).catch(() => {});
    }, 250);
  }

  function scheduleRecoverySave(tab: DocumentTab): void {
    if (recoveryDebounce !== null) {
      clearTimeout(recoveryDebounce);
    }
    recoveryDebounce = setTimeout(() => {
      recoveryDebounce = null;
      if (!tab.dirty) {
        void deleteRecoveryDraft(tab.id).catch(() => {});
        return;
      }
      void saveRecoveryDraft({
        tabId: tab.id,
        path: tab.path,
        title: tab.title,
        content: tab.content,
        lineEnding: tab.lineEnding,
        hasBom: tab.hasBom,
      }).catch(() => {});
    }, 600);
  }

  function fileToTab(
    file: DocumentFileData,
    id = nextTabId(),
    mode: DocumentViewMode = "reading",
    recovery?: RecoveryDraftRecord,
  ): DocumentTab {
    const content = recovery ? recovery.content : file.content;
    return {
      id,
      path: file.path,
      title: file.title,
      content,
      savedContent: file.content,
      lineEnding: recovery ? recovery.lineEnding : file.lineEnding,
      hasBom: recovery ? recovery.hasBom : file.hasBom,
      fingerprint: file.fingerprint,
      readOnly: file.readOnly || file.isLarge,
      isLarge: file.isLarge,
      mode: file.isLarge ? "reading" : mode,
      dirty: content !== file.content,
      externalConflict: false,
      missingOnDisk: false,
    };
  }

  async function refreshRecent(): Promise<void> {
    try {
      recentDocuments = await listRecentDocuments(15);
    } catch {
      recentDocuments = [];
    }
  }

  async function initialize(): Promise<void> {
    if (initialized) return;
    loading = true;
    error = null;

    try {
      const [sessionTabs, drafts] = await Promise.all([
        loadWorkspaceSession().catch(() => []),
        listRecoveryDrafts().catch(() => []),
      ]);
      const draftByTabId = new Map(drafts.map((d) => [d.tabId, d]));
      const restored: DocumentTab[] = [];
      let restoredActive: string | null = null;

      for (const rec of sessionTabs) {
        const draft = draftByTabId.get(rec.id);
        const mode =
          rec.mode === "source" || rec.mode === "split" ? rec.mode : "reading";

        if (rec.path) {
          try {
            const file = await openDocumentFile(rec.path);
            restored.push(fileToTab(file, rec.id, mode, draft));
            if (rec.isActive) restoredActive = rec.id;
          } catch {
            if (draft) {
              restored.push({
                id: rec.id,
                path: rec.path,
                title: rec.title,
                content: draft.content,
                savedContent: "",
                lineEnding: draft.lineEnding,
                hasBom: draft.hasBom,
                fingerprint: null,
                readOnly: false,
                isLarge: false,
                mode,
                dirty: true,
                externalConflict: false,
                missingOnDisk: true,
              });
              if (rec.isActive) restoredActive = rec.id;
            }
          }
        } else if (draft) {
          restored.push({
            id: rec.id,
            path: null,
            title: draft.title,
            content: draft.content,
            savedContent: "",
            lineEnding: draft.lineEnding,
            hasBom: draft.hasBom,
            fingerprint: null,
            readOnly: false,
            isLarge: false,
            mode,
            dirty: true,
            externalConflict: false,
            missingOnDisk: false,
          });
          if (rec.isActive) restoredActive = rec.id;
        }
      }

      // Restore orphaned unsaved drafts if session had none for them.
      for (const draft of drafts) {
        if (!restored.some((t) => t.id === draft.tabId)) {
          restored.push({
            id: draft.tabId,
            path: draft.path,
            title: draft.title,
            content: draft.content,
            savedContent: "",
            lineEnding: draft.lineEnding,
            hasBom: draft.hasBom,
            fingerprint: null,
            readOnly: false,
            isLarge: false,
            mode: "split",
            dirty: true,
            externalConflict: false,
            missingOnDisk: Boolean(draft.path),
          });
        }
      }

      tabs = restored;
      activeId = restoredActive ?? restored[0]?.id ?? null;
      if (activeTab) {
        syncPreviewImmediate(activeTab.content);
      }

      await refreshRecent();
      unlistenDrops = await listenFileDrops((paths) => {
        for (const p of paths) {
          void openPath(p);
        }
      });
      initialized = true;
    } catch (err) {
      error = classifyError(err, { source: "feature:documents" });
    } finally {
      loading = false;
    }
  }

  function newDocument(): void {
    error = null;
    const tab = createUntitledTab(nextTabId(), untitledCounter++);
    const result = insertOrActivateTab(tabs, tab);
    tabs = result.tabs;
    activeId = result.activeId;
    syncPreviewImmediate(tab.content);
    scheduleSessionSave();
  }

  function newDocumentFromContent(title: string, content: string): void {
    error = null;
    const baseTab = createUntitledTab(nextTabId(), untitledCounter++);
    const cleanTitle = title.trim() || baseTab.title;
    const populated: DocumentTab = {
      ...baseTab,
      title: cleanTitle.endsWith(".md") ? cleanTitle : `${cleanTitle}.md`,
      content,
      savedContent: "",
      dirty: content.length > 0,
      mode: "split",
    };
    const result = insertOrActivateTab(tabs, populated);
    tabs = result.tabs;
    activeId = result.activeId;
    syncPreviewImmediate(content);
    scheduleSessionSave();
  }

  async function openPath(path: string): Promise<void> {
    error = null;
    loading = true;
    try {
      const file = await openDocumentFile(path);
      const tab = fileToTab(file);
      const result = insertOrActivateTab(tabs, tab);
      tabs = result.tabs;
      activeId = result.activeId;
      const current = tabs.find((t) => t.id === activeId);
      if (current) {
        syncPreviewImmediate(current.content);
      }
      await refreshRecent();
      scheduleSessionSave();
    } catch (err) {
      error = classifyError(err, { source: "feature:documents:open" });
    } finally {
      loading = false;
    }
  }

  async function openWithDialog(): Promise<void> {
    error = null;
    try {
      const paths = await pickOpenDocumentPaths();
      for (const p of paths) {
        await openPath(p);
      }
    } catch (err) {
      error = classifyError(err, { source: "feature:documents:dialog" });
    }
  }

  async function openRelativeLink(relativePath: string): Promise<void> {
    if (!activeTab?.path) return;
    error = null;
    try {
      const file = await openRelativeDocumentFile(activeTab.path, relativePath);
      const tab = fileToTab(file);
      const result = insertOrActivateTab(tabs, tab);
      tabs = result.tabs;
      activeId = result.activeId;
      const current = tabs.find((t) => t.id === activeId);
      if (current) syncPreviewImmediate(current.content);
      await refreshRecent();
      scheduleSessionSave();
    } catch (err) {
      error = classifyError(err, { source: "feature:documents:link" });
    }
  }

  function selectTab(id: string): void {
    const target = tabs.find((t) => t.id === id);
    if (!target) return;
    activeId = id;
    pendingCloseTabId = null;
    syncPreviewImmediate(target.content);
    scheduleSessionSave();
    void checkExternalChange(target);
  }

  function setMode(mode: DocumentViewMode): void {
    if (!activeTab) return;
    tabs = updateTabMode(tabs, activeTab.id, mode);
    syncPreviewImmediate(activeTab.content);
    scheduleSessionSave();
  }

  function editContent(nextContent: string): void {
    if (!activeTab || activeTab.readOnly) return;
    tabs = updateTabContent(tabs, activeTab.id, nextContent);
    schedulePreview(nextContent);
    const updated = tabs.find((t) => t.id === activeTab.id);
    if (updated) {
      scheduleRecoverySave(updated);
    }
  }

  async function checkExternalChange(tab: DocumentTab): Promise<void> {
    if (!tab.path || !tab.fingerprint) return;
    try {
      const st = await checkDocumentFileStatus(tab.path);
      tabs = tabs.map((t) => {
        if (t.id !== tab.id) return t;
        return {
          ...t,
          missingOnDisk: !st.exists,
          externalConflict:
            st.exists &&
            st.fingerprint !== null &&
            st.fingerprint !== t.fingerprint,
        };
      });
    } catch {
      // Ignore transient stat check errors; explicit save still validates fingerprint.
    }
  }

  async function saveActive(overwriteConflict = false): Promise<void> {
    if (!activeTab) return;
    error = null;
    statusMessage = null;

    let targetPath = activeTab.path;
    if (!targetPath) {
      try {
        targetPath = await pickSaveDocumentPath(activeTab.title);
      } catch (err) {
        error = classifyError(err, { source: "feature:documents:saveDialog" });
        return;
      }
      if (!targetPath) return;
    }

    try {
      const saved = await saveDocumentFile({
        path: targetPath,
        content: activeTab.content,
        lineEnding: activeTab.lineEnding,
        hasBom: activeTab.hasBom,
        expectedFingerprint: activeTab.fingerprint,
        overwriteConflict,
      });

      tabs = markTabSaved(tabs, activeTab.id, {
        path: saved.path,
        title: saved.title,
        fingerprint: saved.fingerprint,
        lineEnding: saved.lineEnding,
        hasBom: saved.hasBom,
      });
      await deleteRecoveryDraft(activeTab.id).catch(() => {});
      await refreshRecent();
      scheduleSessionSave();
      statusMessage = `Saved ${saved.title}`;
    } catch (err) {
      const classified = classifyError(err, {
        source: "feature:documents:save",
      });
      if (classified.code === "EXTERNAL_CONFLICT") {
        tabs = tabs.map((t) =>
          t.id === activeTab.id ? { ...t, externalConflict: true } : t,
        );
      }
      error = classified;
    }
  }

  async function saveActiveAs(): Promise<void> {
    if (!activeTab) return;
    error = null;
    try {
      const targetPath = await pickSaveDocumentPath(
        activeTab.path ?? activeTab.title,
      );
      if (!targetPath) return;

      const saved = await saveDocumentFile({
        path: targetPath,
        content: activeTab.content,
        lineEnding: activeTab.lineEnding,
        hasBom: activeTab.hasBom,
        expectedFingerprint: null,
        overwriteConflict: true,
      });
      tabs = markTabSaved(tabs, activeTab.id, {
        path: saved.path,
        title: saved.title,
        fingerprint: saved.fingerprint,
        lineEnding: saved.lineEnding,
        hasBom: saved.hasBom,
      });
      await deleteRecoveryDraft(activeTab.id).catch(() => {});
      await refreshRecent();
      scheduleSessionSave();
      statusMessage = `Saved as ${saved.title}`;
    } catch (err) {
      error = classifyError(err, { source: "feature:documents:saveAs" });
    }
  }

  async function reloadActiveFromDisk(): Promise<void> {
    if (!activeTab?.path) return;
    error = null;
    try {
      const file = await openDocumentFile(activeTab.path);
      tabs = tabs.map((t) =>
        t.id === activeTab.id ? fileToTab(file, t.id, t.mode) : t,
      );
      await deleteRecoveryDraft(activeTab.id).catch(() => {});
      syncPreviewImmediate(file.content);
      statusMessage = `Reloaded ${file.title} from disk`;
    } catch (err) {
      error = classifyError(err, { source: "feature:documents:reload" });
    }
  }

  async function renameActive(newNameOrPath: string): Promise<void> {
    if (!activeTab?.path) return;
    const trimmed = newNameOrPath.trim();
    if (!trimmed) return;

    const sep = activeTab.path.includes("\\") ? "\\" : "/";
    const parent = activeTab.path.slice(0, activeTab.path.lastIndexOf(sep));
    const targetPath =
      trimmed.includes("\\") || trimmed.includes("/")
        ? trimmed
        : `${parent}${sep}${trimmed}`;

    error = null;
    try {
      const updatedPath = await renameDocumentFile(activeTab.path, targetPath);
      const nextTitle = updatedPath.split(/[\\/]/).pop() ?? activeTab.title;
      tabs = tabs.map((t) =>
        t.id === activeTab.id
          ? { ...t, path: updatedPath, title: nextTitle }
          : t,
      );
      await refreshRecent();
      scheduleSessionSave();
    } catch (err) {
      error = classifyError(err, { source: "feature:documents:rename" });
    }
  }

  function requestCloseTab(id: string, force = false): void {
    const res = closeTabById(tabs, activeId, id, force);
    if (res.blockedByDirty) {
      pendingCloseTabId = id;
      return;
    }

    pendingCloseTabId = null;
    tabs = res.tabs;
    activeId = res.activeId;
    if (res.closed) {
      recentlyClosed = [res.closed, ...recentlyClosed].slice(0, 10);
      void deleteRecoveryDraft(res.closed.id).catch(() => {});
    }
    const next = tabs.find((t) => t.id === activeId);
    syncPreviewImmediate(next?.content ?? "");
    scheduleSessionSave();
  }

  async function reopenLastClosed(): Promise<void> {
    const [last, ...rest] = recentlyClosed;
    if (!last) return;
    recentlyClosed = rest;
    if (last.path) {
      await openPath(last.path);
    } else {
      const tab = createUntitledTab(
        nextTabId(),
        untitledCounter++,
        last.content,
      );
      const res = insertOrActivateTab(tabs, tab);
      tabs = res.tabs;
      activeId = res.activeId;
      syncPreviewImmediate(tab.content);
      scheduleSessionSave();
    }
  }

  function moveTab(fromIndex: number, toIndex: number): void {
    tabs = reorderTabs(tabs, fromIndex, toIndex);
    scheduleSessionSave();
  }

  async function revealActiveInExplorer(): Promise<void> {
    if (!activeTab?.path) return;
    try {
      await revealDocumentInExplorer(activeTab.path);
    } catch (err) {
      error = classifyError(err, { source: "feature:documents:reveal" });
    }
  }

  async function openActiveExternally(): Promise<void> {
    if (!activeTab?.path) return;
    try {
      await openDocumentExternally(activeTab.path);
    } catch (err) {
      error = classifyError(err, { source: "feature:documents:openExt" });
    }
  }

  async function popOutActiveStandalone(): Promise<void> {
    if (!activeTab?.path) return;
    try {
      await openStandaloneViewer(activeTab.path, false);
    } catch (err) {
      error = classifyError(err, { source: "feature:documents:standalone" });
    }
  }

  async function copyActivePath(): Promise<void> {
    if (!activeTab?.path) return;
    await navigator.clipboard?.writeText(activeTab.path).catch(() => {});
    statusMessage = "Copied file path";
  }

  async function resolveAsset(relativePath: string): Promise<string | null> {
    if (!activeTab?.path) return null;
    try {
      return await readDocumentAsset(activeTab.path, relativePath);
    } catch {
      return null;
    }
  }

  async function resolveSidecarText(
    relativePath: string,
  ): Promise<string | null> {
    if (!activeTab?.path) return null;
    try {
      const file = await openRelativeDocumentFile(activeTab.path, relativePath);
      return file.content;
    } catch {
      return null;
    }
  }

  function dispose(): void {
    unlistenDrops?.();
    unlistenDrops = null;
  }

  return {
    get tabs() {
      return tabs;
    },
    get activeId() {
      return activeId;
    },
    get activeTab() {
      return activeTab;
    },
    get recentDocuments() {
      return recentDocuments;
    },
    get recentlyClosed() {
      return recentlyClosed;
    },
    get outline() {
      return outline;
    },
    get previewContent() {
      return previewContent;
    },
    get error() {
      return error;
    },
    get statusMessage() {
      return statusMessage;
    },
    get loading() {
      return loading;
    },
    get hasDirtyTabs() {
      return hasDirtyTabs;
    },
    get readingWidth() {
      return readingWidth;
    },
    set readingWidth(v: "narrow" | "comfortable" | "wide") {
      readingWidth = v;
    },
    get showOutline() {
      return showOutline;
    },
    set showOutline(v: boolean) {
      showOutline = v;
    },
    get distractionFree() {
      return distractionFree;
    },
    set distractionFree(v: boolean) {
      distractionFree = v;
    },
    get wordWrap() {
      return wordWrap;
    },
    set wordWrap(v: boolean) {
      wordWrap = v;
    },
    get editorFontSize() {
      return editorFontSize;
    },
    set editorFontSize(v: number) {
      editorFontSize = Math.min(24, Math.max(11, v));
    },
    get pendingCloseTabId() {
      return pendingCloseTabId;
    },
    setOutline: (next: readonly OutlineHeading[]) => {
      outline = next;
    },
    clearError: () => {
      error = null;
    },
    clearPendingClose: () => {
      pendingCloseTabId = null;
    },
    initialize,
    newDocument,
    newDocumentFromContent,
    openPath,
    openWithDialog,
    openRelativeLink,
    selectTab,
    setMode,
    editContent,
    saveActive,
    saveActiveAs,
    reloadActiveFromDisk,
    renameActive,
    requestCloseTab,
    reopenLastClosed,
    moveTab,
    revealActiveInExplorer,
    openActiveExternally,
    popOutActiveStandalone,
    copyActivePath,
    resolveAsset,
    resolveSidecarText,
    dispose,
  };
}
