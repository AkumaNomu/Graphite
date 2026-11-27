import { windowService } from "../../app/windowService.ts";
import {
  classifyError,
  type StructuredError,
} from "../../lib/errors/appError.ts";
import { fetchRuntimeDiagnostics } from "../../lib/ipc/diagnostics.ts";
import {
  fetchPersistenceStatus,
  openAppDirectory,
} from "../../lib/ipc/storage.ts";
import type {
  AppDirectoryTarget,
  PersistenceStatus,
  RuntimeDiagnostics,
  WindowInfo,
} from "../../lib/ipc/types.ts";

export interface DiagnosticsStateController {
  readonly diagnostics: RuntimeDiagnostics | null;
  readonly windowInfo: WindowInfo | null;
  readonly persistence: PersistenceStatus | null;
  readonly error: StructuredError | null;
  readonly loading: boolean;
  refresh: () => Promise<void>;
  openDirectory: (target: AppDirectoryTarget) => Promise<void>;
}

/**
 * Feature-scoped reactive controller for runtime, window, and persistence diagnostics.
 */
export function createDiagnosticsController(): DiagnosticsStateController {
  let diagnostics = $state<RuntimeDiagnostics | null>(null);
  let windowInfo = $state<WindowInfo | null>(null);
  let persistence = $state<PersistenceStatus | null>(null);
  let error = $state<StructuredError | null>(null);
  let loading = $state<boolean>(false);

  async function refresh(): Promise<void> {
    loading = true;
    error = null;

    try {
      const [runtimeResult, windowResult, persistenceResult] =
        await Promise.all([
          fetchRuntimeDiagnostics(),
          windowService.getMainWindowInfo(),
          fetchPersistenceStatus(),
        ]);

      diagnostics = runtimeResult;
      persistence = persistenceResult;
      if (windowResult.ok) {
        windowInfo = windowResult.value;
      } else {
        windowInfo = null;
        error = windowResult.error;
      }
    } catch (err) {
      diagnostics = null;
      windowInfo = null;
      persistence = null;
      error = classifyError(err, { source: "feature:diagnostics" });
    } finally {
      loading = false;
    }
  }

  async function openDirectory(target: AppDirectoryTarget): Promise<void> {
    error = null;
    try {
      await openAppDirectory(target);
    } catch (err) {
      error = classifyError(err, { source: "feature:diagnostics" });
    }
  }

  return {
    get diagnostics() {
      return diagnostics;
    },
    get windowInfo() {
      return windowInfo;
    },
    get persistence() {
      return persistence;
    },
    get error() {
      return error;
    },
    get loading() {
      return loading;
    },
    refresh,
    openDirectory,
  };
}
