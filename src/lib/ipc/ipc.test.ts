import assert from "node:assert/strict";
import test from "node:test";

import { invokeCommand } from "./client.ts";
import { IpcError, normalizeIpcError } from "./errors.ts";

test("normalizeIpcError preserves structured backend payloads", () => {
  const err = normalizeIpcError({
    kind: "application",
    code: "INVALID_INPUT",
    message: "Name is required",
  });

  assert.ok(err instanceof IpcError);
  assert.equal(err.kind, "application");
  assert.equal(err.code, "INVALID_INPUT");
  assert.equal(err.message, "Name is required");
});

test("normalizeIpcError wraps unexpected JS errors as infrastructure failures", () => {
  const err = normalizeIpcError(new Error("WebView bridge unavailable"));

  assert.equal(err.kind, "infrastructure");
  assert.equal(err.code, "IPC_TRANSPORT_ERROR");
  assert.equal(err.message, "WebView bridge unavailable");
});

test("invokeCommand returns typed response and maps rejections to IpcError", async () => {
  const ok = await invokeCommand<{ ok: boolean }>(
    "ping",
    undefined,
    async () => ({
      ok: true,
    }),
  );
  assert.deepEqual(ok, { ok: true });

  await assert.rejects(
    () =>
      invokeCommand("fail", undefined, async () => {
        throw {
          kind: "infrastructure",
          code: "INTERNAL_ERROR",
          message: "Backend failure",
        };
      }),
    (err: unknown) =>
      err instanceof IpcError &&
      err.kind === "infrastructure" &&
      err.code === "INTERNAL_ERROR" &&
      err.message === "Backend failure",
  );
});
