import { invokeCommand } from "./client.ts";
import type { RuntimeDiagnostics } from "./types.ts";

export function fetchRuntimeDiagnostics(): Promise<RuntimeDiagnostics> {
  return invokeCommand<RuntimeDiagnostics>("get_runtime_diagnostics");
}
