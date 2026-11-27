import "./styles/tokens.css";
import "./styles/global.css";
import { mount } from "svelte";

async function bootstrap(): Promise<void> {
  const target = document.getElementById("app");
  if (!target) {
    throw new Error("Root element #app not found in index.html");
  }

  const params = new URLSearchParams(window.location.search);
  const mode = params.get("mode");
  const windowId = params.get("windowId");
  const noteId = params.get("noteId");

  if (mode === "sticky" && noteId) {
    const { default: StickyNoteWindowView } =
      await import("./features/notes/StickyNoteWindowView.svelte");
    mount(StickyNoteWindowView, { target, props: { noteId } });
    return;
  }

  if (mode === "viewer" && windowId) {
    const { default: StandaloneViewerView } =
      await import("./features/documents/StandaloneViewerView.svelte");
    mount(StandaloneViewerView, { target, props: { windowId } });
    return;
  }

  const { default: App } = await import("./App.svelte");
  mount(App, { target });
}

void bootstrap();
