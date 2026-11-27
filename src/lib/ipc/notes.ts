import { listen } from "@tauri-apps/api/event";

import { invokeCommand } from "./client.ts";
import type { NoteColor, StickyNoteRecord } from "./types.ts";

export function listStickyNotes(): Promise<StickyNoteRecord[]> {
  return invokeCommand<StickyNoteRecord[]>("list_sticky_notes");
}

export function getStickyNote(id: string): Promise<StickyNoteRecord> {
  return invokeCommand<StickyNoteRecord, { id: string }>("get_sticky_note", {
    id,
  });
}

export function createStickyNote(
  input: {
    readonly title?: string;
    readonly content?: string;
    readonly projectId?: string;
    readonly color?: NoteColor;
    readonly alwaysOnTop?: boolean;
  },
  openWindow = true,
): Promise<StickyNoteRecord> {
  return invokeCommand<
    StickyNoteRecord,
    { input: typeof input; openWindow: boolean }
  >("create_sticky_note", { input, openWindow });
}

export function updateStickyNote(input: {
  readonly id: string;
  readonly title?: string;
  readonly content?: string;
  readonly projectId?: string | null;
  readonly color?: NoteColor;
  readonly pinned?: boolean;
  readonly archived?: boolean;
  readonly alwaysOnTop?: boolean;
}): Promise<StickyNoteRecord> {
  return invokeCommand<StickyNoteRecord, { input: typeof input }>(
    "update_sticky_note",
    { input },
  );
}

export function duplicateStickyNote(id: string): Promise<StickyNoteRecord> {
  return invokeCommand<StickyNoteRecord, { id: string }>(
    "duplicate_sticky_note",
    { id },
  );
}

export function deleteStickyNote(id: string): Promise<void> {
  return invokeCommand<void, { id: string }>("delete_sticky_note", { id });
}

export function openStickyNoteWindow(id: string): Promise<void> {
  return invokeCommand<void, { id: string }>("open_sticky_note_window", {
    id,
  });
}

export function closeStickyNoteWindow(id: string): Promise<void> {
  return invokeCommand<void, { id: string }>("close_sticky_note_window", {
    id,
  });
}

export function hideMainWindowToTray(): Promise<void> {
  return invokeCommand<void>("hide_main_window_to_tray");
}

export async function listenNavigationEvents(
  onNavigate: (targetId: string) => void,
): Promise<() => void> {
  try {
    return await listen<string>("graphite://navigate", (event) => {
      if (typeof event.payload === "string") {
        onNavigate(event.payload);
      }
    });
  } catch {
    return () => {};
  }
}
