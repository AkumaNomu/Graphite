import assert from "node:assert/strict";
import test from "node:test";

import { IpcError } from "../ipc/errors.ts";
import { ApplicationError, classifyError } from "./appError.ts";

test("classifyError marks render-phase failures as rendering errors", () => {
  const result = classifyError(new Error("Template crashed"), {
    source: "feature:diagnostics",
    phase: "render",
  });

  assert.equal(result.category, "rendering");
  assert.equal(result.code, "VIEW_RENDER_ERROR");
  assert.equal(result.source, "feature:diagnostics");
  assert.equal(result.recoverable, true);
});

test("classifyError distinguishes IPC transport errors from native runtime errors", () => {
  const ipcTransport = classifyError(
    new IpcError({
      kind: "infrastructure",
      code: "IPC_TRANSPORT_ERROR",
      message: "Bridge unavailable",
    }),
    { source: "ipc:diagnostics" },
  );
  assert.equal(ipcTransport.category, "ipc");

  const nativeRuntime = classifyError(
    new IpcError({
      kind: "infrastructure",
      code: "INTERNAL_ERROR",
      message: "Window handle missing",
    }),
    { source: "ipc:window" },
  );
  assert.equal(nativeRuntime.category, "native_runtime");
});

test("classifyError maps ApplicationError and backend application IpcError to application", () => {
  const appErr = classifyError(
    new ApplicationError("INVALID_NAVIGATION_TARGET", "Unknown view"),
    { source: "shell:navigation" },
  );
  assert.equal(appErr.category, "application");
  assert.equal(appErr.code, "INVALID_NAVIGATION_TARGET");

  const backendValidation = classifyError(
    new IpcError({
      kind: "application",
      code: "INVALID_INPUT",
      message: "Title cannot be empty",
    }),
    { source: "ipc:window" },
  );
  assert.equal(backendValidation.category, "application");
  assert.equal(backendValidation.code, "INVALID_INPUT");
});
