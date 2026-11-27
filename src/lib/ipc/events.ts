import { listen } from "@tauri-apps/api/event";

export async function listenOpenDocumentEvents(
  onOpenDocument: (path: string) => void,
): Promise<() => void> {
  try {
    return await listen<string>("graphite://open-document", (event) => {
      if (typeof event.payload === "string" && event.payload.length > 0) {
        onOpenDocument(event.payload);
      }
    });
  } catch {
    return () => {};
  }
}

export async function listenOpenProjectEvents(
  onOpenProject: (projectId: string) => void,
): Promise<() => void> {
  try {
    return await listen<string>("graphite://open-project", (event) => {
      if (typeof event.payload === "string" && event.payload.length > 0) {
        onOpenProject(event.payload);
      }
    });
  } catch {
    return () => {};
  }
}
