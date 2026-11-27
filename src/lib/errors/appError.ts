import { IpcError } from "../ipc/errors.ts";

export type ErrorCategory =
  "rendering" | "ipc" | "application" | "native_runtime";

export interface StructuredError {
  readonly category: ErrorCategory;
  readonly code: string;
  readonly message: string;
  readonly source: string;
  readonly timestamp: string;
  readonly recoverable: boolean;
  readonly details?: string;
}

/**
 * Frontend application-logic error (validation, navigation, feature state).
 */
export class ApplicationError extends Error {
  readonly code: string;
  readonly recoverable: boolean;

  constructor(code: string, message: string, recoverable = true) {
    super(message);
    this.name = "ApplicationError";
    this.code = code;
    this.recoverable = recoverable;
  }
}

export interface ErrorClassificationContext {
  readonly source: string;
  readonly phase?: "render" | "runtime";
}

function formatDetails(err: unknown): string | undefined {
  if (err instanceof Error && err.stack) {
    return err.stack;
  }
  return undefined;
}

/**
 * Classifies any thrown value into one of the four runtime error domains.
 */
export function classifyError(
  err: unknown,
  context: ErrorClassificationContext,
): StructuredError {
  const timestamp = new Date().toISOString();
  const details = formatDetails(err);

  if (context.phase === "render") {
    const message =
      err instanceof Error && err.message
        ? err.message
        : "An unexpected error occurred while rendering this view.";

    return {
      category: "rendering",
      code: "VIEW_RENDER_ERROR",
      message,
      source: context.source,
      timestamp,
      recoverable: true,
      ...(details ? { details } : {}),
    };
  }

  if (err instanceof ApplicationError) {
    return {
      category: "application",
      code: err.code,
      message: err.message,
      source: context.source,
      timestamp,
      recoverable: err.recoverable,
      ...(details ? { details } : {}),
    };
  }

  if (err instanceof IpcError) {
    const isTransportFailure =
      err.code === "IPC_TRANSPORT_ERROR" || err.code === "UNKNOWN_IPC_ERROR";

    const category: ErrorCategory = isTransportFailure
      ? "ipc"
      : err.kind === "application"
        ? "application"
        : "native_runtime";

    return {
      category,
      code: err.code,
      message: err.message,
      source: context.source,
      timestamp,
      recoverable: true,
      ...(details ? { details } : {}),
    };
  }

  if (err instanceof Error) {
    return {
      category: "application",
      code: "UNEXPECTED_APPLICATION_ERROR",
      message: err.message || "An unexpected application error occurred.",
      source: context.source,
      timestamp,
      recoverable: true,
      ...(details ? { details } : {}),
    };
  }

  return {
    category: "application",
    code: "UNKNOWN_APPLICATION_ERROR",
    message:
      typeof err === "string" && err.trim().length > 0
        ? err
        : "An unknown application error occurred.",
    source: context.source,
    timestamp,
    recoverable: true,
  };
}
