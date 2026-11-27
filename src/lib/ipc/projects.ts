import { open } from "@tauri-apps/plugin-dialog";

import { invokeCommand } from "./client.ts";
import type {
  FileTreeEntry,
  ProjectActivityRecord,
  ProjectDirectoryEntry,
  ProjectRecord,
  ProjectResourceRecord,
  ProjectStatus,
  ProjectTaskRecord,
  ResourceKind,
  TaskPriority,
} from "./types.ts";

export function listProjects(): Promise<ProjectRecord[]> {
  return invokeCommand<ProjectRecord[]>("list_projects");
}

export function createProject(input: {
  readonly name: string;
  readonly description?: string;
  readonly color?: string;
  readonly icon?: string;
  readonly status?: ProjectStatus;
  readonly primaryDir?: string;
}): Promise<ProjectRecord> {
  return invokeCommand<ProjectRecord, { input: typeof input }>(
    "create_project",
    { input },
  );
}

export function updateProject(input: {
  readonly id: string;
  readonly name?: string;
  readonly description?: string;
  readonly color?: string;
  readonly icon?: string;
  readonly status?: ProjectStatus;
  readonly pinned?: boolean;
  readonly primaryDir?: string;
  readonly ignoredDirs?: readonly string[];
}): Promise<ProjectRecord> {
  return invokeCommand<ProjectRecord, { input: typeof input }>(
    "update_project",
    { input },
  );
}

export function reorderProjects(orderedIds: readonly string[]): Promise<void> {
  return invokeCommand<void, { orderedIds: readonly string[] }>(
    "reorder_projects",
    { orderedIds },
  );
}

export function deleteProject(projectId: string): Promise<void> {
  return invokeCommand<void, { projectId: string }>("delete_project", {
    projectId,
  });
}

export function addProjectDirectory(
  projectId: string,
  path: string,
  label?: string,
): Promise<ProjectDirectoryEntry> {
  return invokeCommand<
    ProjectDirectoryEntry,
    { projectId: string; path: string; label?: string }
  >(
    "add_project_directory",
    label === undefined ? { projectId, path } : { projectId, path, label },
  );
}

export function removeProjectDirectory(directoryId: string): Promise<void> {
  return invokeCommand<void, { directoryId: string }>(
    "remove_project_directory",
    { directoryId },
  );
}

export function listProjectResources(
  projectId: string,
): Promise<ProjectResourceRecord[]> {
  return invokeCommand<ProjectResourceRecord[], { projectId: string }>(
    "list_project_resources",
    { projectId },
  );
}

export function addProjectResource(input: {
  readonly projectId: string;
  readonly kind: ResourceKind;
  readonly title: string;
  readonly target: string;
  readonly pinned?: boolean;
}): Promise<ProjectResourceRecord> {
  return invokeCommand<ProjectResourceRecord, { input: typeof input }>(
    "add_project_resource",
    { input },
  );
}

export function toggleProjectResourcePinned(
  resourceId: string,
  pinned: boolean,
): Promise<void> {
  return invokeCommand<void, { resourceId: string; pinned: boolean }>(
    "toggle_project_resource_pinned",
    { resourceId, pinned },
  );
}

export function removeProjectResource(resourceId: string): Promise<void> {
  return invokeCommand<void, { resourceId: string }>(
    "remove_project_resource",
    { resourceId },
  );
}

export function listProjectTasks(
  projectId: string,
): Promise<ProjectTaskRecord[]> {
  return invokeCommand<ProjectTaskRecord[], { projectId: string }>(
    "list_project_tasks",
    { projectId },
  );
}

export function createProjectTask(input: {
  readonly projectId: string;
  readonly title: string;
  readonly description?: string;
  readonly priority?: TaskPriority;
  readonly dueDate?: string;
}): Promise<ProjectTaskRecord> {
  return invokeCommand<ProjectTaskRecord, { input: typeof input }>(
    "create_project_task",
    { input },
  );
}

export function updateProjectTask(input: {
  readonly id: string;
  readonly title?: string;
  readonly description?: string;
  readonly completed?: boolean;
  readonly priority?: TaskPriority;
  readonly dueDate?: string;
}): Promise<ProjectTaskRecord> {
  return invokeCommand<ProjectTaskRecord, { input: typeof input }>(
    "update_project_task",
    { input },
  );
}

export function deleteProjectTask(taskId: string): Promise<void> {
  return invokeCommand<void, { taskId: string }>("delete_project_task", {
    taskId,
  });
}

export function listProjectActivity(
  projectId: string,
  limit?: number,
): Promise<ProjectActivityRecord[]> {
  return invokeCommand<
    ProjectActivityRecord[],
    { projectId: string; limit?: number }
  >(
    "list_project_activity",
    limit === undefined ? { projectId } : { projectId, limit },
  );
}

export function browseProjectDirectory(
  projectId: string,
  targetDir: string,
  filter?: string,
): Promise<FileTreeEntry[]> {
  return invokeCommand<
    FileTreeEntry[],
    { projectId: string; targetDir: string; filter?: string }
  >(
    "browse_project_directory",
    filter === undefined
      ? { projectId, targetDir }
      : { projectId, targetDir, filter },
  );
}

export function revealProjectDirectory(path: string): Promise<void> {
  return invokeCommand<void, { path: string }>("reveal_project_directory", {
    path,
  });
}

export function openProjectInTerminal(projectId: string): Promise<void> {
  return invokeCommand<void, { projectId: string }>(
    "open_project_in_terminal",
    { projectId },
  );
}

export function openProjectInEditor(projectId: string): Promise<void> {
  return invokeCommand<void, { projectId: string }>("open_project_in_editor", {
    projectId,
  });
}

export function openProjectUrl(url: string): Promise<void> {
  return invokeCommand<void, { url: string }>("open_project_url", { url });
}

export async function pickProjectDirectory(): Promise<string | null> {
  const res = await open({
    directory: true,
    multiple: false,
  });
  return typeof res === "string" ? res : null;
}
