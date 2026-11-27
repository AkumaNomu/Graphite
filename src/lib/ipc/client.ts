import { invoke } from "@tauri-apps/api/core";

import { normalizeIpcError } from "./errors.ts";

export type CommandArgs = Record<string, unknown>;
export type Invoker<TResponse = unknown> = (
  command: string,
  args?: CommandArgs,
) => Promise<TResponse>;

/**
 * Centralized IPC invocation boundary. All frontend-to-Rust commands must go through here.
 */
export async function invokeCommand<
  TResponse,
  TArgs extends CommandArgs | undefined = undefined,
>(
  command: string,
  args?: TArgs,
  invoker: Invoker<TResponse> = invoke,
): Promise<TResponse> {
  try {
    return await invoker(command, args);
  } catch (err) {
    const ipcError = normalizeIpcError(err);
    console.error(
      `[IPC:${command}] ${ipcError.kind}/${ipcError.code}: ${ipcError.message}`,
    );
    throw ipcError;
  }
}
