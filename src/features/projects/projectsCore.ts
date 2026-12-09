import type {
  ProjectRecord,
  ProjectStatus,
  ProjectTaskRecord,
} from "../../lib/ipc/types.ts";

export type ProjectStatusFilter = "all" | ProjectStatus;
export type TaskCompletionFilter = "all" | "open" | "completed";

const INTERNAL_DOC_EXTENSIONS = new Set([
  "md",
  "mdx",
  "markdown",
  "txt",
  "json",
  "yaml",
  "yml",
  "toml",
  "ts",
  "tsx",
  "js",
  "jsx",
  "mjs",
  "cjs",
  "svelte",
  "rs",
  "py",
  "c",
  "cpp",
  "h",
  "hpp",
  "html",
  "css",
  "sql",
  "sh",
  "ps1",
  "diff",
  "log",
  "csv",
  "tsv",
]);

export function filterProjects(
  projects: readonly ProjectRecord[],
  statusFilter: ProjectStatusFilter,
  query = "",
): ProjectRecord[] {
  const q = query.trim().toLowerCase();
  return projects.filter((p) => {
    if (statusFilter === "all") {
      if (p.status === "archived") return false;
    } else if (p.status !== statusFilter) {
      return false;
    }
    if (!q) return true;
    return (
      p.name.toLowerCase().includes(q) ||
      p.description.toLowerCase().includes(q)
    );
  });
}

export function filterProjectTasks(
  tasks: readonly ProjectTaskRecord[],
  completionFilter: TaskCompletionFilter,
): ProjectTaskRecord[] {
  return tasks.filter((task) => {
    if (completionFilter === "open") return !task.completed;
    if (completionFilter === "completed") return task.completed;
    return true;
  });
}

export function isInternallyOpenableFile(extension: string | null): boolean {
  if (!extension) return false;
  return INTERNAL_DOC_EXTENSIONS.has(extension.toLowerCase());
}
