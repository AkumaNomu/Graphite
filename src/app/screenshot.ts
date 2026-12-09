import html2canvas from "html2canvas";

async function copyScreenshot(fullPage: boolean): Promise<void> {
  const root = document.querySelector<HTMLElement>("#app");
  if (!root) throw new Error("Graphite app root is unavailable.");
  if (!navigator.clipboard?.write) {
    throw new Error("Image clipboard access is unavailable in this window.");
  }

  const canvas = await html2canvas(root, {
    backgroundColor: getComputedStyle(document.body).backgroundColor,
    scale: window.devicePixelRatio || 1,
    width: root.scrollWidth,
    ...(fullPage ? {} : { height: root.scrollHeight }),
    windowWidth: root.scrollWidth,
    ...(fullPage ? {} : { windowHeight: root.scrollHeight }),
    scrollX: 0,
    scrollY: 0,
    logging: false,
    ...(fullPage
      ? {
          onclone: (clonedDocument: Document) => {
            const app = clonedDocument.querySelector<HTMLElement>("#app");
            if (!app) return;

            for (const element of [
              clonedDocument.documentElement,
              clonedDocument.body,
              app,
              ...Array.from(app.querySelectorAll<HTMLElement>("*")),
            ]) {
              const style =
                clonedDocument.defaultView?.getComputedStyle(element);
              const hasVerticalOverflow =
                element.scrollHeight > element.clientHeight + 1 &&
                (style?.overflowY === "auto" ||
                  style?.overflowY === "scroll" ||
                  style?.overflow === "hidden");
              if (
                element === clonedDocument.documentElement ||
                element === clonedDocument.body ||
                element.classList.contains("app-shell") ||
                element.classList.contains("workspace-shell") ||
                element.classList.contains("workspace-view") ||
                hasVerticalOverflow
              ) {
                element.style.setProperty("height", "auto", "important");
                element.style.setProperty("max-height", "none", "important");
                element.style.setProperty("min-height", "0", "important");
                element.style.setProperty("overflow-y", "visible", "important");
                if (hasVerticalOverflow) {
                  element.style.setProperty("flex", "none", "important");
                }
              }
            }
          },
        }
      : {}),
  });
  const blob = await new Promise<Blob>((resolve, reject) => {
    canvas.toBlob((image) => {
      if (image) resolve(image);
      else reject(new Error("Could not encode the app screenshot."));
    }, "image/png");
  });
  await navigator.clipboard.write([new ClipboardItem({ "image/png": blob })]);
}

export function copyAppScreenshot(): Promise<void> {
  return copyScreenshot(false);
}

export function copyFullPageScreenshot(): Promise<void> {
  return copyScreenshot(true);
}
