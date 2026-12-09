import { invokeCommand } from "./client.ts";

export interface BlueprintVaultManifest {
  readonly format: "graphite.blueprint";
  readonly version: 1;
  readonly id: string;
  readonly name: string;
  readonly description?: string;
  readonly platforms?: readonly string[];
  readonly entry?: string;
}

export interface BlueprintResource {
  readonly identity: string;
  readonly kind: string;
  readonly id: string;
  readonly name: string;
  readonly relativePath: string;
  readonly value: Readonly<Record<string, unknown>>;
  readonly references: readonly string[];
  readonly fingerprint: string;
  readonly stale: boolean;
}

export interface BlueprintVaultConflict {
  readonly id: string;
  readonly identity: string;
  readonly relativePath: string;
  readonly expectedFingerprint: string;
  readonly observedFingerprint: string;
  readonly recoveryDirectory: string;
}

export interface BlueprintMutationResult {
  readonly snapshot: BlueprintVaultSnapshot;
  readonly conflict: BlueprintVaultConflict | null;
}

export interface BlueprintResourcePatch {
  readonly identity: string;
  readonly expectedFingerprint: string;
  readonly patch: Readonly<Record<string, unknown>>;
}

export interface BlueprintStagedOperation {
  readonly id: string;
  readonly status:
    "prepared" | "applying" | "complete" | "partial" | "restored";
  readonly appliedPaths: readonly string[];
  readonly failedPath: string | null;
  readonly failure: string | null;
  readonly recoveryDirectory: string;
}

export interface BlueprintBatchMutationResult {
  readonly snapshot: BlueprintVaultSnapshot;
  readonly conflict: BlueprintVaultConflict | null;
  readonly stagedOperation: BlueprintStagedOperation | null;
}

export interface BlueprintCreateResourceResult {
  readonly snapshot: BlueprintVaultSnapshot;
  readonly identity: string;
  readonly conflict: BlueprintVaultConflict | null;
  readonly stagedOperation: BlueprintStagedOperation | null;
}

export interface BlueprintDiagnostic {
  readonly code: string;
  readonly message: string;
  readonly relativePath: string;
  readonly resourceIdentity?: string | null;
  readonly recoveryId?: string | null;
}

export interface BlueprintStagedFileSummary {
  readonly index: number;
  readonly path: string;
  readonly applied: boolean;
  readonly beforeFingerprint: string;
  readonly afterFingerprint: string;
}

export interface BlueprintStagedFileReview extends BlueprintStagedFileSummary {
  readonly beforeContent: string;
  readonly afterContent: string;
  readonly currentContent: string | null;
  readonly currentFingerprint: string | null;
}

export interface BlueprintStagedOperationReview {
  readonly operation: BlueprintStagedOperation;
  readonly files: readonly BlueprintStagedFileSummary[];
  readonly selectedFile: BlueprintStagedFileReview;
}

export interface BlueprintVaultSnapshot {
  readonly handle: string;
  readonly name: string;
  readonly entry?: string | null;
  readonly rootPath: string;
  readonly revision: number;
  readonly resources: readonly BlueprintResource[];
  readonly reverseReferences: Readonly<Record<string, readonly string[]>>;
  readonly conflicts: readonly BlueprintVaultConflict[];
  readonly diagnostics: readonly BlueprintDiagnostic[];
  readonly canUndo: boolean;
  readonly canRedo: boolean;
}

export interface BlueprintConflictReview {
  readonly id: string;
  readonly identity: string;
  readonly externalContent: string;
  readonly intendedContent: string;
  readonly currentContent: string;
  readonly externalResource: Readonly<Record<string, unknown>> | null;
  readonly intendedResource: Readonly<Record<string, unknown>> | null;
  readonly baseResource: Readonly<Record<string, unknown>> | null;
  readonly observedFingerprint: string;
}

export interface BlueprintAssetContent {
  readonly identity: string;
  readonly relativePath: string;
  readonly mimeType: string;
  readonly fingerprint: string;
  readonly contentBase64: string;
}

export interface BlueprintCanvasLayout {
  readonly version: number;
  readonly positions: Readonly<
    Record<string, { readonly x: number; readonly y: number }>
  >;
  readonly savedViews: readonly BlueprintSavedView[];
  readonly visualGroups: readonly BlueprintVisualGroup[];
}

export interface BlueprintBoardPosition {
  readonly x: number;
  readonly y: number;
  readonly parentFrameId?: string | null;
  readonly [key: string]: unknown;
}

export interface BlueprintBoardFrame {
  readonly id: string;
  readonly name: string;
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
  readonly parentFrameId?: string | null;
  readonly [key: string]: unknown;
}

export interface BlueprintBoard {
  readonly version: number;
  readonly positions: Readonly<Record<string, BlueprintBoardPosition>>;
  readonly frames: readonly BlueprintBoardFrame[];
  readonly [key: string]: unknown;
}

export interface BlueprintBoardRead {
  readonly board: BlueprintBoard;
  readonly fingerprint: string | null;
  readonly fromLegacy: boolean;
}

export interface BlueprintBoardWrite {
  readonly board: BlueprintBoardRead | null;
  readonly conflict: BlueprintVaultConflict | null;
  readonly snapshot: BlueprintVaultSnapshot;
}

export interface BlueprintSavedView {
  readonly id: string;
  readonly name: string;
  readonly lens: string;
  readonly focusIdentity?: string | null;
}

export interface BlueprintVisualGroup {
  readonly id: string;
  readonly name: string;
  readonly members: readonly string[];
}

export interface BlueprintSessionState {
  readonly version: number;
  readonly persisted?: boolean;
  readonly zoom: number;
  readonly panX: number;
  readonly panY: number;
  readonly selectedIdentity?: string | null;
  readonly openTabs: readonly string[];
  readonly expandedRows?: Readonly<Record<string, boolean>>;
  readonly collapsedFrames?: Readonly<Record<string, boolean>>;
  readonly boardPreferences?: {
    readonly pageMode: "structural" | "schematic" | "compact";
    readonly minimap: boolean;
    readonly navigation: boolean;
    readonly conditions: boolean;
    readonly components: boolean;
    readonly assets: boolean;
  };
  readonly resourceViewports: Readonly<
    Record<
      string,
      { readonly zoom: number; readonly panX: number; readonly panY: number }
    >
  >;
}

export interface BlueprintVaultChangeBatch {
  readonly revision: number;
  readonly changedPaths: readonly string[];
  readonly snapshot: BlueprintVaultSnapshot;
}

export interface BlueprintVaultInitPreview {
  readonly rootPath: string;
  readonly manifest: BlueprintVaultManifest;
  readonly filesToCreate: readonly string[];
  readonly existingFiles: readonly string[];
}

export function pickBlueprintVaultDirectory(): Promise<string | null> {
  return invokeCommand<string | null>("pick_blueprint_vault_directory");
}

export function previewBlueprintVaultInitialization(
  rootPath: string,
  manifest: BlueprintVaultManifest,
): Promise<BlueprintVaultInitPreview> {
  return invokeCommand<
    BlueprintVaultInitPreview,
    { rootPath: string; manifest: BlueprintVaultManifest }
  >("preview_blueprint_vault_initialization", {
    rootPath,
    manifest,
  });
}

export function initializeBlueprintVault(
  rootPath: string,
  manifest: BlueprintVaultManifest,
): Promise<BlueprintVaultSnapshot> {
  return invokeCommand<
    BlueprintVaultSnapshot,
    { rootPath: string; manifest: BlueprintVaultManifest }
  >("initialize_blueprint_vault", { rootPath, manifest });
}

export function openBlueprintVault(
  rootPath: string,
): Promise<BlueprintVaultSnapshot> {
  return invokeCommand<BlueprintVaultSnapshot, { rootPath: string }>(
    "open_blueprint_vault",
    { rootPath },
  );
}

export function getBlueprintVaultSnapshot(
  handle: string,
): Promise<BlueprintVaultSnapshot> {
  return invokeCommand<BlueprintVaultSnapshot, { handle: string }>(
    "get_blueprint_vault_snapshot",
    { handle },
  );
}

export function setBlueprintEntryPage(
  handle: string,
  identity: string,
): Promise<BlueprintVaultSnapshot> {
  return invokeCommand<
    BlueprintVaultSnapshot,
    { handle: string; identity: string }
  >("set_blueprint_entry_page", { handle, identity });
}

export function closeBlueprintVault(handle: string): Promise<void> {
  return invokeCommand<void, { handle: string }>("close_blueprint_vault", {
    handle,
  });
}

export function pollBlueprintVaultChanges(
  handle: string,
): Promise<BlueprintVaultChangeBatch | null> {
  return invokeCommand<BlueprintVaultChangeBatch | null, { handle: string }>(
    "poll_blueprint_vault_changes",
    { handle },
  );
}

export function readBlueprintResource(
  handle: string,
  identity: string,
): Promise<BlueprintResource> {
  return invokeCommand<BlueprintResource, { handle: string; identity: string }>(
    "read_blueprint_resource",
    { handle, identity },
  );
}

export function readBlueprintAsset(
  handle: string,
  identity: string,
): Promise<BlueprintAssetContent> {
  return invokeCommand<
    BlueprintAssetContent,
    { handle: string; identity: string }
  >("read_blueprint_asset", { handle, identity });
}

export function replaceBlueprintAsset(
  handle: string,
  identity: string,
  expectedFingerprint: string,
): Promise<BlueprintVaultSnapshot | null> {
  return invokeCommand<
    BlueprintVaultSnapshot | null,
    { handle: string; identity: string; expectedFingerprint: string }
  >("replace_blueprint_asset", {
    handle,
    identity,
    expectedFingerprint,
  });
}

export function readBlueprintLayout(
  handle: string,
): Promise<BlueprintCanvasLayout> {
  return invokeCommand<BlueprintCanvasLayout, { handle: string }>(
    "read_blueprint_layout",
    { handle },
  );
}

export function readBlueprintBoard(
  handle: string,
): Promise<BlueprintBoardRead> {
  return invokeCommand<BlueprintBoardRead, { handle: string }>(
    "read_blueprint_board",
    { handle },
  );
}

export function saveBlueprintBoard(
  handle: string,
  board: BlueprintBoard,
  expectedFingerprint: string | null,
): Promise<BlueprintBoardWrite> {
  return invokeCommand<
    BlueprintBoardWrite,
    {
      handle: string;
      board: BlueprintBoard;
      expectedFingerprint: string | null;
    }
  >("save_blueprint_board", { handle, board, expectedFingerprint });
}

export function commitBlueprintBoardArrangement(
  handle: string,
  board: BlueprintBoard,
  expectedFingerprint: string | null,
): Promise<BlueprintBatchMutationResult> {
  return invokeCommand<
    BlueprintBatchMutationResult,
    {
      handle: string;
      board: BlueprintBoard;
      expectedFingerprint: string | null;
    }
  >("commit_blueprint_board_arrangement", {
    handle,
    board,
    expectedFingerprint,
  });
}

export function saveBlueprintLayout(
  handle: string,
  layout: BlueprintCanvasLayout,
): Promise<BlueprintCanvasLayout> {
  return invokeCommand<
    BlueprintCanvasLayout,
    { handle: string; layout: BlueprintCanvasLayout }
  >("save_blueprint_layout", { handle, layout });
}

export function readBlueprintSession(
  handle: string,
): Promise<BlueprintSessionState> {
  return invokeCommand<BlueprintSessionState, { handle: string }>(
    "read_blueprint_session",
    { handle },
  );
}

export function saveBlueprintSession(
  handle: string,
  session: BlueprintSessionState,
): Promise<BlueprintSessionState> {
  return invokeCommand<
    BlueprintSessionState,
    { handle: string; session: BlueprintSessionState }
  >("save_blueprint_session", { handle, session });
}

export function applyBlueprintResourcePatch(
  handle: string,
  identity: string,
  expectedFingerprint: string,
  patch: Readonly<Record<string, unknown>>,
  baseResource: Readonly<Record<string, unknown>>,
): Promise<BlueprintMutationResult> {
  return invokeCommand<
    BlueprintMutationResult,
    {
      handle: string;
      identity: string;
      expectedFingerprint: string;
      patch: Readonly<Record<string, unknown>>;
      baseResource: Readonly<Record<string, unknown>>;
    }
  >("apply_blueprint_resource_patch", {
    handle,
    identity,
    expectedFingerprint,
    patch,
    baseResource,
  });
}

export function applyBlueprintResourcePatches(
  handle: string,
  patches: readonly BlueprintResourcePatch[],
): Promise<BlueprintBatchMutationResult> {
  return invokeCommand<
    BlueprintBatchMutationResult,
    { handle: string; patches: readonly BlueprintResourcePatch[] }
  >("apply_blueprint_resource_patches", { handle, patches });
}

export function createBlueprintPageAndConnect(
  handle: string,
  resource: Readonly<Record<string, unknown>>,
  patch: BlueprintResourcePatch,
  board: BlueprintBoard,
  expectedBoardFingerprint: string | null,
): Promise<BlueprintBatchMutationResult> {
  return invokeCommand<
    BlueprintBatchMutationResult,
    {
      handle: string;
      resource: Readonly<Record<string, unknown>>;
      patch: BlueprintResourcePatch;
      board: BlueprintBoard;
      expectedBoardFingerprint: string | null;
    }
  >("create_blueprint_page_and_connect", {
    handle,
    resource,
    patch,
    board,
    expectedBoardFingerprint,
  });
}

export function createBlueprintComponentAndExtract(
  handle: string,
  resource: Readonly<Record<string, unknown>>,
  patch: BlueprintResourcePatch,
  board: BlueprintBoard,
  expectedBoardFingerprint: string | null,
): Promise<BlueprintBatchMutationResult> {
  return invokeCommand("create_blueprint_component_and_extract", {
    handle,
    resource,
    patch,
    board,
    expectedBoardFingerprint,
  });
}

export function undoBlueprintResourceEdit(
  handle: string,
): Promise<BlueprintMutationResult> {
  return invokeCommand<BlueprintMutationResult, { handle: string }>(
    "undo_blueprint_resource_edit",
    { handle },
  );
}

export function redoBlueprintResourceEdit(
  handle: string,
): Promise<BlueprintMutationResult> {
  return invokeCommand<BlueprintMutationResult, { handle: string }>(
    "redo_blueprint_resource_edit",
    { handle },
  );
}

export function createBlueprintResource(
  handle: string,
  resource: Readonly<Record<string, unknown>>,
): Promise<BlueprintCreateResourceResult> {
  return invokeCommand<
    BlueprintCreateResourceResult,
    { handle: string; resource: Readonly<Record<string, unknown>> }
  >("create_blueprint_resource", { handle, resource });
}

export function deleteBlueprintResource(
  handle: string,
  identity: string,
  expectedFingerprint: string,
): Promise<BlueprintVaultSnapshot> {
  return invokeCommand<
    BlueprintVaultSnapshot,
    { handle: string; identity: string; expectedFingerprint: string }
  >("delete_blueprint_resource", { handle, identity, expectedFingerprint });
}

export function inspectBlueprintConflict(
  handle: string,
  conflictId: string,
): Promise<BlueprintConflictReview> {
  return invokeCommand<
    BlueprintConflictReview,
    { handle: string; conflictId: string }
  >("inspect_blueprint_conflict", { handle, conflictId });
}

export function resolveBlueprintConflict(
  handle: string,
  conflictId: string,
  resolution: "reload" | "merge",
  mergedResource?: Readonly<Record<string, unknown>>,
): Promise<BlueprintMutationResult> {
  return invokeCommand<
    BlueprintMutationResult,
    {
      handle: string;
      conflictId: string;
      resolution: string;
      mergedResource?: Readonly<Record<string, unknown>>;
    }
  >("resolve_blueprint_conflict", {
    handle,
    conflictId,
    resolution,
    ...(mergedResource ? { mergedResource } : {}),
  });
}

export function inspectBlueprintStagedOperation(
  handle: string,
  operationId: string,
  fileIndex: number,
): Promise<BlueprintStagedOperationReview> {
  return invokeCommand<
    BlueprintStagedOperationReview,
    {
      handle: string;
      operationId: string;
      fileIndex: number;
    }
  >("inspect_blueprint_staged_operation", { handle, operationId, fileIndex });
}

export function resolveBlueprintStagedOperation(
  handle: string,
  operationId: string,
  resolution: "finish" | "restore",
): Promise<BlueprintBatchMutationResult> {
  return invokeCommand<
    BlueprintBatchMutationResult,
    {
      handle: string;
      operationId: string;
      resolution: string;
    }
  >("resolve_blueprint_staged_operation", { handle, operationId, resolution });
}
