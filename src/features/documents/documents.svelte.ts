import {
  classifyError,
  type StructuredError,
} from "../../lib/errors/appError.ts";
import {
  checkDocumentFileStatus,
  deleteRecoveryDraft,
  listRecoveryDrafts,
  listenFileDrops,
  loadWorkspaceSession,
  openDocumentExternally,
  openDocumentFile,
  openPdfDocument,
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
import { openProjectUrl } from "../../lib/ipc/projects.ts";
import type {
  DocumentFileData,
  RecoveryDraftRecord,
} from "../../lib/ipc/types.ts";
import {
  closeTabById,
  createUntitledTab,
  duplicateTab as duplicateDocumentTab,
  insertOrActivateTab,
  markTabSaved,
  reorderTabs,
  setTabPinned,
  updateTabContent,
  type ClosedTabSnapshot,
  type DocumentTab,
  type DocumentViewMode,
} from "./tabCore.ts";

let untitledCounter = 1;
let tabIdCounter = 1;

function nextTabId(): string {
  return `doc_tab_${Date.now().toString(36)}_${tabIdCounter++}`;
}

export function createDocumentsController(isActive: () => boolean) {
  let tabs = $state<DocumentTab[]>([]);
  let activeId = $state<string | null>(null);
  let recentlyClosed = $state<ClosedTabSnapshot[]>([]);
  let error = $state<StructuredError | null>(null);
  let statusMessage = $state<string | null>(null);
  let loading = $state(false);
  let initialized = $state(false);
  let savingTabId = $state<string | null>(null);

  let pendingCloseTabId = $state<string | null>(null);
  let pendingCloseTabIds = $state<string[] | null>(null);

  const recoveryTimers = new Map<string, ReturnType<typeof setTimeout>>();
  let sessionDebounce: ReturnType<typeof setTimeout> | null = null;
  let unlistenDrops: (() => void) | null = null;

  const activeTab = $derived(tabs.find((t) => t.id === activeId) ?? null);
  const hasDirtyTabs = $derived(tabs.some((t) => t.dirty));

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
        pinned: tab.pinned,
        sortOrder: index,
        isActive: tab.id === activeId,
      }));
      void saveWorkspaceSession(records).catch((err) => {
        error = classifyError(err, { source: "feature:documents:session" });
      });
    }, 250);
  }

  function scheduleRecoverySave(tab: DocumentTab): void {
    clearRecoveryTimer(tab.id);
    recoveryTimers.set(
      tab.id,
      setTimeout(() => {
        recoveryTimers.delete(tab.id);
        const write = tab.dirty
          ? saveRecoveryDraft({
              tabId: tab.id,
              path: tab.path,
              title: tab.title,
              content: tab.content,
              lineEnding: tab.lineEnding,
              hasBom: tab.hasBom,
            })
          : deleteRecoveryDraft(tab.id);
        void write.catch((err) => {
          error = classifyError(err, { source: "feature:documents:recovery" });
        });
      }, 600),
    );
  }

  function clearRecoveryTimer(id: string): void {
    clearTimeout(recoveryTimers.get(id));
    recoveryTimers.delete(id);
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
      pinned: false,
      dirty: content !== file.content,
      externalConflict: false,
      missingOnDisk: false,
    };
  }

  async function loadDocumentTab(
    path: string,
    id = nextTabId(),
    mode: DocumentViewMode = "reading",
    recovery?: RecoveryDraftRecord,
  ): Promise<DocumentTab> {
    if (/\.pdf$/i.test(path)) {
      const pdf = await openPdfDocument(path);
      return {
        id,
        path: pdf.path,
        title: pdf.title,
        content: "",
        savedContent: "",
        lineEnding: "lf",
        hasBom: false,
        fingerprint: pdf.fingerprint,
        readOnly: true,
        isLarge: true,
        mode: "reading",
        pinned: false,
        dirty: false,
        externalConflict: false,
        missingOnDisk: false,
        pdfDataUrl: pdf.dataUri,
      };
    }
    return fileToTab(await openDocumentFile(path), id, mode, recovery);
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
            const restoredTab = await loadDocumentTab(
              rec.path,
              rec.id,
              mode,
              draft,
            );
            restored.push({
              ...restoredTab,
              pinned: rec.pinned,
            });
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
                pinned: rec.pinned,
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
            pinned: false,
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
            pinned: false,
            dirty: true,
            externalConflict: false,
            missingOnDisk: Boolean(draft.path),
          });
        }
      }

      tabs = restored;
      activeId = restoredActive ?? restored[0]?.id ?? null;

      unlistenDrops = await listenFileDrops((paths) => {
        if (isActive()) for (const path of paths) void openPath(path);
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
    scheduleSessionSave();
  }

  function newDocumentFromContent(title: string, content: string): void {
    error = null;
    const baseTab = createUntitledTab(nextTabId(), untitledCounter++);
    const cleanTitle = title.trim() || baseTab.title;
    const populated: DocumentTab = {
      ...baseTab,
      title: /\.mdx?$/i.test(cleanTitle) ? cleanTitle : `${cleanTitle}.mdx`,
      content,
      savedContent: "",
      dirty: content.length > 0,
      mode: "split",
    };
    const result = insertOrActivateTab(tabs, populated);
    tabs = result.tabs;
    activeId = result.activeId;
    scheduleRecoverySave(populated);
    scheduleSessionSave();
  }

  async function openPath(path: string): Promise<void> {
    error = null;
    loading = true;
    try {
      const tab = await loadDocumentTab(path);
      const result = insertOrActivateTab(tabs, tab);
      tabs = result.tabs;
      activeId = result.activeId;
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
    scheduleSessionSave();
    void checkExternalChange(target);
  }

  function moveTab(fromId: string, toId: string): void {
    const from = tabs.findIndex((tab) => tab.id === fromId);
    const to = tabs.findIndex((tab) => tab.id === toId);
    if (from < 0 || to < 0 || tabs[from]?.pinned !== tabs[to]?.pinned) return;
    tabs = reorderTabs(tabs, from, to);
    scheduleSessionSave();
  }

  function pinTab(id: string): void {
    const target = tabs.find((tab) => tab.id === id);
    if (!target) return;
    tabs = setTabPinned(tabs, id, !target.pinned);
    scheduleSessionSave();
  }

  function duplicateActive(): void {
    const source = activeTab;
    if (!source) return;
    const copy = duplicateDocumentTab(
      source,
      nextTabId(),
      `Copy of ${source.title}`,
    );
    const result = insertOrActivateTab(tabs, copy);
    tabs = result.tabs;
    activeId = result.activeId;
    scheduleRecoverySave(copy);
    scheduleSessionSave();
  }

  function closeTabs(ids: readonly string[], force = false): void {
    if (ids.some((id) => tabs.find((tab) => tab.id === id)?.dirty) && !force) {
      pendingCloseTabIds = [...ids];
      return;
    }
    for (const id of ids) requestCloseTab(id, true);
    pendingCloseTabIds = null;
  }

  function editContent(nextContent: string): void {
    if (!activeTab || activeTab.readOnly) return;
    tabs = updateTabContent(tabs, activeTab.id, nextContent);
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
        if (
          t.id !== tab.id ||
          t.path !== tab.path ||
          t.fingerprint !== tab.fingerprint
        )
          return t;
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
    if (!activeTab || activeTab.readOnly) return;
    await saveTab(activeTab, false, overwriteConflict);
  }

  async function saveActiveAs(): Promise<void> {
    if (!activeTab || activeTab.isLarge) return;
    await saveTab(activeTab, true, false);
  }

  async function saveTab(
    tab: DocumentTab,
    saveAs: boolean,
    overwriteConflict: boolean,
  ): Promise<void> {
    if (savingTabId) return;
    savingTabId = tab.id;
    error = null;
    statusMessage = null;
    try {
      const targetPath = saveAs
        ? await pickSaveDocumentPath(tab.path ?? tab.title)
        : (tab.path ?? (await pickSaveDocumentPath(tab.title)));
      if (!targetPath) return;

      const saved = await saveDocumentFile({
        path: targetPath,
        content: tab.content,
        lineEnding: tab.lineEnding,
        hasBom: tab.hasBom,
        expectedFingerprint: saveAs ? null : tab.fingerprint,
        overwriteConflict: saveAs || overwriteConflict,
      });
      tabs = markTabSaved(tabs, tab.id, saved, tab.content);
      const updated = tabs.find((item) => item.id === tab.id);
      if (updated?.dirty) scheduleRecoverySave(updated);
      else {
        clearRecoveryTimer(tab.id);
        void deleteRecoveryDraft(tab.id).catch((err) => {
          error = classifyError(err, { source: "feature:documents:recovery" });
        });
      }
      scheduleSessionSave();
      statusMessage = saveAs
        ? `Saved as ${saved.title}`
        : `Saved ${saved.title}`;
    } catch (err) {
      const classified = classifyError(err, {
        source: "feature:documents:save",
      });
      if (classified.code === "EXTERNAL_CONFLICT") {
        tabs = tabs.map((item) =>
          item.id === tab.id ? { ...item, externalConflict: true } : item,
        );
      }
      error = classified;
    } finally {
      savingTabId = null;
    }
  }

  async function reloadActiveFromDisk(): Promise<void> {
    const tab = activeTab;
    if (!tab?.path || savingTabId) return;
    error = null;
    try {
      const file = await openDocumentFile(tab.path);
      const current = tabs.find((item) => item.id === tab.id);
      if (
        current?.path !== tab.path ||
        current.content !== tab.content ||
        current.fingerprint !== tab.fingerprint ||
        savingTabId === tab.id
      )
        return;
      tabs = tabs.map((t) =>
        t.id === tab.id ? fileToTab(file, t.id, t.mode) : t,
      );
      clearRecoveryTimer(tab.id);
      await deleteRecoveryDraft(tab.id);
      statusMessage = `Reloaded ${file.title} from disk`;
    } catch (err) {
      error = classifyError(err, { source: "feature:documents:reload" });
    }
  }

  async function renameActive(newNameOrPath: string): Promise<void> {
    if (!activeTab) return;
    const trimmed = newNameOrPath.trim();
    if (!trimmed) return;

    if (!activeTab.path) {
      const nextTitle = /\.mdx?$/i.test(trimmed) ? trimmed : `${trimmed}.mdx`;
      tabs = tabs.map((tab) =>
        tab.id === activeTab.id ? { ...tab, title: nextTitle } : tab,
      );
      scheduleSessionSave();
      return;
    }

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
      scheduleSessionSave();
    } catch (err) {
      error = classifyError(err, { source: "feature:documents:rename" });
    }
  }

  function requestCloseTab(id: string, force = false): void {
    if (id === savingTabId) return;
    const res = closeTabById(tabs, activeId, id, force);
    if (res.blockedByDirty) {
      pendingCloseTabId = id;
      return;
    }

    pendingCloseTabId = null;
    pendingCloseTabIds = null;
    tabs = res.tabs;
    activeId = res.activeId;
    if (res.closed) {
      recentlyClosed = [res.closed, ...recentlyClosed].slice(0, 10);
      clearRecoveryTimer(id);
      void deleteRecoveryDraft(res.closed.id).catch(() => {});
    }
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
      scheduleSessionSave();
    }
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

  async function openWebLink(url: string): Promise<void> {
    try {
      await openProjectUrl(url);
    } catch (err) {
      error = classifyError(err, { source: "feature:documents:webLink" });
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
    try {
      if (!navigator.clipboard?.writeText) {
        throw new Error("Clipboard access is unavailable in this window.");
      }
      await navigator.clipboard.writeText(activeTab.path);
      statusMessage = "Copied file path";
    } catch (err) {
      error = classifyError(err, { source: "feature:documents:clipboard" });
    }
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
    get recentlyClosed() {
      return recentlyClosed;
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
    get saving() {
      return savingTabId !== null;
    },
    get hasDirtyTabs() {
      return hasDirtyTabs;
    },
    get pendingCloseTabId() {
      return pendingCloseTabId;
    },
    get pendingCloseTabIds() {
      return pendingCloseTabIds;
    },
    clearError: () => {
      error = null;
    },
    clearPendingClose: () => {
      pendingCloseTabId = null;
      pendingCloseTabIds = null;
    },
    initialize,
    newDocument,
    newDocumentFromContent,
    openPath,
    openWithDialog,
    openRelativeLink,
    selectTab,
    moveTab,
    pinTab,
    duplicateActive,
    closeTabs,
    editContent,
    saveActive,
    saveActiveAs,
    reloadActiveFromDisk,
    renameActive,
    requestCloseTab,
    reopenLastClosed,
    revealActiveInExplorer,
    openActiveExternally,
    openWebLink,
    popOutActiveStandalone,
    copyActivePath,
    resolveAsset,
    resolveSidecarText,
    dispose,
  };
}
