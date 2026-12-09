import type { LineEnding } from "../../lib/ipc/types.ts";

export type DocumentViewMode = "reading" | "source" | "split";

export interface DocumentTab {
  readonly id: string;
  readonly path: string | null;
  readonly title: string;
  readonly content: string;
  readonly pdfDataUrl?: string;
  readonly savedContent: string;
  readonly lineEnding: LineEnding;
  readonly hasBom: boolean;
  readonly fingerprint: string | null;
  readonly readOnly: boolean;
  readonly isLarge: boolean;
  readonly mode: DocumentViewMode;
  readonly pinned: boolean;
  readonly dirty: boolean;
  readonly externalConflict: boolean;
  readonly missingOnDisk: boolean;
}

export interface ClosedTabSnapshot {
  readonly id: string;
  readonly path: string | null;
  readonly title: string;
  readonly content: string;
  readonly mode: DocumentViewMode;
}

export function createUntitledTab(
  id: string,
  indexNumber: number,
  initialContent = "# Untitled\n\n",
): DocumentTab {
  return {
    id,
    path: null,
    title: `Untitled-${indexNumber}.mdx`,
    content: initialContent,
    savedContent: initialContent,
    lineEnding: "lf",
    hasBom: false,
    fingerprint: null,
    readOnly: false,
    isLarge: false,
    mode: "split",
    pinned: false,
    dirty: false,
    externalConflict: false,
    missingOnDisk: false,
  };
}

export function insertOrActivateTab(
  tabs: readonly DocumentTab[],
  nextTab: DocumentTab,
): { readonly tabs: DocumentTab[]; readonly activeId: string } {
  const existingByPath = nextTab.path
    ? tabs.find((t) => t.path === nextTab.path)
    : undefined;

  if (existingByPath) {
    return {
      tabs: [...tabs],
      activeId: existingByPath.id,
    };
  }

  return {
    tabs: [...tabs, nextTab],
    activeId: nextTab.id,
  };
}

export function updateTabContent(
  tabs: readonly DocumentTab[],
  tabId: string,
  content: string,
): DocumentTab[] {
  return tabs.map((tab) => {
    if (tab.id !== tabId) return tab;
    return {
      ...tab,
      content,
      dirty: content !== tab.savedContent,
    };
  });
}

export function updateTabMode(
  tabs: readonly DocumentTab[],
  tabId: string,
  mode: DocumentViewMode,
): DocumentTab[] {
  return tabs.map((tab) => (tab.id === tabId ? { ...tab, mode } : tab));
}

export function markTabSaved(
  tabs: readonly DocumentTab[],
  tabId: string,
  meta: {
    readonly path: string;
    readonly title: string;
    readonly fingerprint: string;
    readonly lineEnding: LineEnding;
    readonly hasBom: boolean;
  },
  writtenContent: string,
): DocumentTab[] {
  return tabs.map((tab) => {
    if (tab.id !== tabId) return tab;
    return {
      ...tab,
      path: meta.path,
      title: meta.title,
      savedContent: writtenContent,
      fingerprint: meta.fingerprint,
      lineEnding: meta.lineEnding,
      hasBom: meta.hasBom,
      dirty: tab.content !== writtenContent,
      externalConflict: false,
      missingOnDisk: false,
    };
  });
}

export function closeTabById(
  tabs: readonly DocumentTab[],
  activeId: string | null,
  targetId: string,
  force = false,
): {
  readonly blockedByDirty: boolean;
  readonly tabs: DocumentTab[];
  readonly activeId: string | null;
  readonly closed?: ClosedTabSnapshot;
} {
  const idx = tabs.findIndex((t) => t.id === targetId);
  if (idx === -1) {
    return { blockedByDirty: false, tabs: [...tabs], activeId };
  }

  const target = tabs[idx]!;
  if (target.dirty && !force) {
    return { blockedByDirty: true, tabs: [...tabs], activeId };
  }

  const nextTabs = tabs.filter((t) => t.id !== targetId);
  let nextActive = activeId;
  if (activeId === targetId) {
    const neighbor = nextTabs[idx] ?? nextTabs[idx - 1] ?? null;
    nextActive = neighbor?.id ?? null;
  }

  return {
    blockedByDirty: false,
    tabs: nextTabs,
    activeId: nextActive,
    closed: {
      id: target.id,
      path: target.path,
      title: target.title,
      content: target.content,
      mode: target.mode,
    },
  };
}

export function reorderTabs(
  tabs: readonly DocumentTab[],
  fromIndex: number,
  toIndex: number,
): DocumentTab[] {
  if (
    fromIndex === toIndex ||
    fromIndex < 0 ||
    toIndex < 0 ||
    fromIndex >= tabs.length ||
    toIndex >= tabs.length
  ) {
    return [...tabs];
  }

  const copy = [...tabs];
  const [moved] = copy.splice(fromIndex, 1);
  if (moved) {
    copy.splice(toIndex, 0, moved);
  }
  return copy;
}

export function setTabPinned(
  tabs: readonly DocumentTab[],
  tabId: string,
  pinned: boolean,
): DocumentTab[] {
  const updated = tabs.map((tab) =>
    tab.id === tabId ? { ...tab, pinned } : tab,
  );
  const pinnedTabs = updated.filter((tab) => tab.pinned);
  const regularTabs = updated.filter((tab) => !tab.pinned);
  return [...pinnedTabs, ...regularTabs];
}

export function duplicateTab(
  tab: DocumentTab,
  id: string,
  title: string,
): DocumentTab {
  return {
    ...tab,
    id,
    path: null,
    title,
    savedContent: "",
    fingerprint: null,
    lineEnding: "lf",
    hasBom: false,
    readOnly: false,
    isLarge: false,
    pinned: false,
    dirty: true,
    externalConflict: false,
    missingOnDisk: false,
  };
}
