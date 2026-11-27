import assert from "node:assert/strict";
import test from "node:test";

import { IpcError } from "../lib/ipc/errors.ts";
import {
  createWindowService,
  formatWindowTitle,
  MAIN_WINDOW_ID,
} from "./windowService.ts";

test("formatWindowTitle builds consistent main window titles", () => {
  assert.equal(formatWindowTitle(), "Graphite");
  assert.equal(formatWindowTitle("  "), "Graphite");
  assert.equal(formatWindowTitle("Diagnostics"), "Graphite — Diagnostics");
});

test("windowService forwards main window id and classifies errors", async () => {
  let receivedTitle = "";
  let receivedId: string | undefined;

  const okService = createWindowService({
    getWindowInfo: async (id) => ({
      id: id ?? MAIN_WINDOW_ID,
      kind: "main",
      title: "Graphite",
      visible: true,
      focused: true,
      maximized: false,
      minimized: false,
    }),
    setWindowTitle: async (title, id) => {
      receivedTitle = title;
      receivedId = id;
    },
  });

  const syncResult = await okService.syncMainWindowTitle("Home");
  assert.equal(syncResult.ok, true);
  assert.equal(receivedTitle, "Graphite — Home");
  assert.equal(receivedId, "main");

  const errService = createWindowService({
    getWindowInfo: async () => {
      throw new IpcError({
        kind: "infrastructure",
        code: "INTERNAL_ERROR",
        message: "Window handle unavailable",
      });
    },
    setWindowTitle: async () => {},
  });

  const infoResult = await errService.getMainWindowInfo();
  assert.equal(infoResult.ok, false);
  if (!infoResult.ok) {
    assert.equal(infoResult.error.category, "native_runtime");
    assert.equal(infoResult.error.code, "INTERNAL_ERROR");
  }
});
