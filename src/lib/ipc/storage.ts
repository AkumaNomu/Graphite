import { open, save } from "@tauri-apps/plugin-dialog";

import { invokeCommand } from "./client.ts";
import type {
  AppDirectoryTarget,
  AppSettings,
  BackupExportSummary,
  MaintenanceSummary,
  PersistenceStatus,
  RestoreSummary,
  SettingsPatch,
} from "./types.ts";

export function fetchPersistenceStatus(): Promise<PersistenceStatus> {
  return invokeCommand<PersistenceStatus>("get_persistence_status");
}

export function fetchSettings(): Promise<AppSettings> {
  return invokeCommand<AppSettings>("get_settings");
}

export function updateSettings(patch: SettingsPatch): Promise<AppSettings> {
  return invokeCommand<AppSettings, { patch: SettingsPatch }>(
    "update_settings",
    { patch },
  );
}

export function openAppDirectory(target?: AppDirectoryTarget): Promise<void> {
  return invokeCommand<void, { target?: AppDirectoryTarget }>(
    "open_app_directory",
    target === undefined ? undefined : { target },
  );
}

export function fetchShortcutWarning(): Promise<string | null> {
  return invokeCommand<string | null>("get_shortcut_warning");
}

export async function exportWorkspaceBackupWithDialog(): Promise<BackupExportSummary | null> {
  const destination = await save({
    title: "Export Graphite Workspace Backup",
    defaultPath: "graphite-workspace-backup.json",
    filters: [{ name: "Graphite Backup Bundle", extensions: ["json"] }],
  });
  if (!destination) {
    return null;
  }
  return invokeCommand<BackupExportSummary, { destination?: string }>(
    "export_workspace_backup",
    { destination },
  );
}

export async function restoreWorkspaceBackupWithDialog(): Promise<RestoreSummary | null> {
  const picked = await open({
    title: "Restore Graphite Workspace Backup",
    multiple: false,
    filters: [{ name: "Graphite Backup Bundle", extensions: ["json"] }],
  });
  if (typeof picked !== "string" || !picked) {
    return null;
  }
  return invokeCommand<RestoreSummary, { bundlePath: string }>(
    "restore_workspace_backup",
    { bundlePath: picked },
  );
}

export function runStorageMaintenance(): Promise<MaintenanceSummary> {
  return invokeCommand<MaintenanceSummary>("run_storage_maintenance");
}
