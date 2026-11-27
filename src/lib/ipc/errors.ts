import type { IpcErrorKind, IpcErrorPayload } from "./types.ts";

export class IpcError extends Error {
  readonly kind: IpcErrorKind;
  readonly code: string;

  constructor(payload: IpcErrorPayload, options?: ErrorOptions) {
    super(payload.message, options);
    this.name = "IpcError";
    this.kind = payload.kind;
    this.code = payload.code;
  }
}

function isIpcErrorPayload(value: unknown): value is IpcErrorPayload {
  if (typeof value !== "object" || value === null) {
    return false;
  }

  const candidate = value as Record<string, unknown>;
  return (
    (candidate.kind === "application" || candidate.kind === "infrastructure") &&
    typeof candidate.code === "string" &&
    typeof candidate.message === "string"
  );
}

/**
 * Normalizes any thrown IPC rejection into a predictable IpcError instance.
 */
export function normalizeIpcError(err: unknown): IpcError {
  if (err instanceof IpcError) {
    return err;
  }

  if (isIpcErrorPayload(err)) {
    return new IpcError(err);
  }

  if (err instanceof Error) {
    return new IpcError(
      {
        kind: "infrastructure",
        code: "IPC_TRANSPORT_ERROR",
        message: err.message || "An unexpected IPC error occurred.",
      },
      { cause: err },
    );
  }

  if (typeof err === "string" && err.trim().length > 0) {
    return new IpcError({
      kind: "infrastructure",
      code: "IPC_TRANSPORT_ERROR",
      message: err,
    });
  }

  return new IpcError({
    kind: "infrastructure",
    code: "UNKNOWN_IPC_ERROR",
    message: "An unknown error occurred while communicating with the backend.",
  });
}
