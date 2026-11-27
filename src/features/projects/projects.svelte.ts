import {
  classifyError,
  type StructuredError,
} from "../../lib/errors/appError.ts";
import { openDocumentExternally } from "../../lib/ipc/documents.ts";
import {
  addProjectDirectory,
  addProjectResource,
  browseProjectDirectory,
  createProject,
  createProjectTask,
  deleteProject,
  deleteProjectTask,
  listProjectActivity,
  listProjectResources,
  listProjects,
  listProjectTasks,
  openProjectInEditor,
  openProjectInTerminal,
  openProjectUrl,
  pickProjectDirectory,
  removeProjectDirectory,
  removeProjectResource,
  reorderProjects,
  revealProjectDirectory,
  toggleProjectResourcePinned,
  updateProject,
  updateProjectTask,
} from "../../lib/ipc/projects.ts";
import type {
  FileTreeEntry,
  ProjectActivityRecord,
  ProjectRecord,
  ProjectResourceRecord,
  ProjectStatus,
  ProjectTaskRecord,
  ResourceKind,
  TaskPriority,
} from "../../lib/ipc/types.ts";
import {
  filterProjects,
  filterProjectTasks,
  type ProjectStatusFilter,
  type TaskCompletionFilter,
} from "./projectsCore.ts";

export function createProjectsController() {
  let projects = $state<ProjectRecord[]>([]);
  let activeProjectId = $state<string | null>(null);
  let resources = $state<ProjectResourceRecord[]>([]);
  let tasks = $state<ProjectTaskRecord[]>([]);
  let activity = $state<ProjectActivityRecord[]>([]);
  let expandedDirs = $state<Record<string, FileTreeEntry[]>>({});

  let statusFilter = $state<ProjectStatusFilter>("all");
  let taskFilter = $state<TaskCompletionFilter>("all");
  let searchQuery = $state("");
  let fileFilter = $state("");

  let loading = $state(false);
  let error = $state<StructuredError | null>(null);
  let pendingDeleteProjectId = $state<string | null>(null);

  const visibleProjects = $derived(
    filterProjects(projects, statusFilter, searchQuery),
  );
  const activeProject = $derived(
    projects.find((p) => p.id === activeProjectId) ?? null,
  );
  const visibleTasks = $derived(filterProjectTasks(tasks, taskFilter));
  const pinnedResources = $derived(resources.filter((r) => r.pinned));

  async function loadProjectDetails(projectId: string): Promise<void> {
    try {
      const [resList, taskList, actList] = await Promise.all([
        listProjectResources(projectId),
        listProjectTasks(projectId),
        listProjectActivity(projectId, 25),
      ]);
      resources = resList;
      tasks = taskList;
      activity = actList;
      expandedDirs = {};

      const proj = projects.find((p) => p.id === projectId);
      if (proj?.primaryDir && proj.primaryDirExists) {
        await expandDirectory(proj.primaryDir);
      }
    } catch (err) {
      error = classifyError(err, { source: "feature:projects:details" });
    }
  }

  async function loadAll(preferredId?: string | null): Promise<void> {
    loading = true;
    error = null;
    try {
      projects = await listProjects();
      const targetId =
        preferredId && projects.some((p) => p.id === preferredId)
          ? preferredId
          : activeProjectId && projects.some((p) => p.id === activeProjectId)
            ? activeProjectId
            : (visibleProjects[0]?.id ?? projects[0]?.id ?? null);

      activeProjectId = targetId;
      if (targetId) {
        await loadProjectDetails(targetId);
      } else {
        resources = [];
        tasks = [];
        activity = [];
        expandedDirs = {};
      }
    } catch (err) {
      error = classifyError(err, { source: "feature:projects:list" });
    } finally {
      loading = false;
    }
  }

  async function selectProject(id: string): Promise<void> {
    activeProjectId = id;
    pendingDeleteProjectId = null;
    await loadProjectDetails(id);
  }

  async function createNewProject(input: {
    readonly name: string;
    readonly description?: string;
    readonly primaryDir?: string;
    readonly status?: ProjectStatus;
  }): Promise<void> {
    error = null;
    try {
      const created = await createProject(input);
      await loadAll(created.id);
    } catch (err) {
      error = classifyError(err, { source: "feature:projects:create" });
    }
  }

  async function editProject(
    id: string,
    patch: {
      readonly name?: string;
      readonly description?: string;
      readonly status?: ProjectStatus;
      readonly pinned?: boolean;
      readonly primaryDir?: string;
      readonly ignoredDirs?: readonly string[];
    },
  ): Promise<void> {
    error = null;
    try {
      await updateProject({ id, ...patch });
      await loadAll(id);
    } catch (err) {
      error = classifyError(err, { source: "feature:projects:update" });
    }
  }

  async function moveProjectOrder(index: number, delta: -1 | 1): Promise<void> {
    const targetIdx = index + delta;
    if (targetIdx < 0 || targetIdx >= projects.length) return;
    const copy = [...projects];
    const [moved] = copy.splice(index, 1);
    if (!moved) return;
    copy.splice(targetIdx, 0, moved);
    projects = copy;
    try {
      await reorderProjects(copy.map((p) => p.id));
    } catch (err) {
      error = classifyError(err, { source: "feature:projects:reorder" });
    }
  }

  async function confirmDeleteProject(id: string): Promise<void> {
    error = null;
    pendingDeleteProjectId = null;
    try {
      await deleteProject(id);
      await loadAll(null);
    } catch (err) {
      error = classifyError(err, { source: "feature:projects:delete" });
    }
  }

  async function linkExtraDirectory(): Promise<void> {
    if (!activeProject) return;
    try {
      const picked = await pickProjectDirectory();
      if (!picked) return;
      await addProjectDirectory(activeProject.id, picked);
      await loadAll(activeProject.id);
    } catch (err) {
      error = classifyError(err, { source: "feature:projects:addDir" });
    }
  }

  async function unlinkExtraDirectory(directoryId: string): Promise<void> {
    if (!activeProject) return;
    try {
      await removeProjectDirectory(directoryId);
      await loadAll(activeProject.id);
    } catch (err) {
      error = classifyError(err, { source: "feature:projects:removeDir" });
    }
  }

  async function expandDirectory(dirPath: string): Promise<void> {
    if (!activeProject) return;
    try {
      const entries = await browseProjectDirectory(
        activeProject.id,
        dirPath,
        fileFilter || undefined,
      );
      expandedDirs = { ...expandedDirs, [dirPath]: entries };
    } catch (err) {
      error = classifyError(err, { source: "feature:projects:browse" });
    }
  }

  function collapseDirectory(dirPath: string): void {
    const copy = { ...expandedDirs };
    delete copy[dirPath];
    expandedDirs = copy;
  }

  async function refreshExpandedDirectories(): Promise<void> {
    const keys = Object.keys(expandedDirs);
    for (const dir of keys) {
      await expandDirectory(dir);
    }
  }

  async function createResource(input: {
    readonly kind: ResourceKind;
    readonly title: string;
    readonly target: string;
    readonly pinned?: boolean;
  }): Promise<void> {
    if (!activeProject) return;
    error = null;
    try {
      await addProjectResource({ projectId: activeProject.id, ...input });
      await loadProjectDetails(activeProject.id);
    } catch (err) {
      error = classifyError(err, { source: "feature:projects:addResource" });
    }
  }

  async function togglePinResource(
    resourceId: string,
    pinned: boolean,
  ): Promise<void> {
    if (!activeProject) return;
    try {
      await toggleProjectResourcePinned(resourceId, pinned);
      await loadProjectDetails(activeProject.id);
    } catch (err) {
      error = classifyError(err, { source: "feature:projects:pinResource" });
    }
  }

  async function deleteResource(resourceId: string): Promise<void> {
    if (!activeProject) return;
    try {
      await removeProjectResource(resourceId);
      await loadProjectDetails(activeProject.id);
    } catch (err) {
      error = classifyError(err, { source: "feature:projects:removeResource" });
    }
  }

  async function addTask(input: {
    readonly title: string;
    readonly priority?: TaskPriority;
    readonly dueDate?: string;
  }): Promise<void> {
    if (!activeProject) return;
    error = null;
    try {
      await createProjectTask({ projectId: activeProject.id, ...input });
      await loadProjectDetails(activeProject.id);
    } catch (err) {
      error = classifyError(err, { source: "feature:projects:addTask" });
    }
  }

  async function toggleTaskCompleted(task: ProjectTaskRecord): Promise<void> {
    if (!activeProject) return;
    try {
      await updateProjectTask({ id: task.id, completed: !task.completed });
      await loadProjectDetails(activeProject.id);
    } catch (err) {
      error = classifyError(err, { source: "feature:projects:toggleTask" });
    }
  }

  async function removeTask(taskId: string): Promise<void> {
    if (!activeProject) return;
    try {
      await deleteProjectTask(taskId);
      await loadProjectDetails(activeProject.id);
    } catch (err) {
      error = classifyError(err, { source: "feature:projects:deleteTask" });
    }
  }

  async function revealDir(path: string): Promise<void> {
    try {
      await revealProjectDirectory(path);
    } catch (err) {
      error = classifyError(err, { source: "feature:projects:reveal" });
    }
  }

  async function openExternalFile(path: string): Promise<void> {
    try {
      await openDocumentExternally(path);
    } catch (err) {
      error = classifyError(err, { source: "feature:projects:openExternal" });
    }
  }

  async function openInTerminal(projectId: string): Promise<void> {
    try {
      await openProjectInTerminal(projectId);
    } catch (err) {
      error = classifyError(err, { source: "feature:projects:terminal" });
    }
  }

  async function openInEditor(projectId: string): Promise<void> {
    try {
      await openProjectInEditor(projectId);
    } catch (err) {
      error = classifyError(err, { source: "feature:projects:editor" });
    }
  }

  async function openUrlResource(url: string): Promise<void> {
    try {
      await openProjectUrl(url);
    } catch (err) {
      error = classifyError(err, { source: "feature:projects:url" });
    }
  }

  return {
    get projects() {
      return projects;
    },
    get visibleProjects() {
      return visibleProjects;
    },
    get activeProject() {
      return activeProject;
    },
    get resources() {
      return resources;
    },
    get pinnedResources() {
      return pinnedResources;
    },
    get tasks() {
      return tasks;
    },
    get visibleTasks() {
      return visibleTasks;
    },
    get activity() {
      return activity;
    },
    get expandedDirs() {
      return expandedDirs;
    },
    get statusFilter() {
      return statusFilter;
    },
    set statusFilter(v: ProjectStatusFilter) {
      statusFilter = v;
    },
    get taskFilter() {
      return taskFilter;
    },
    set taskFilter(v: TaskCompletionFilter) {
      taskFilter = v;
    },
    get searchQuery() {
      return searchQuery;
    },
    set searchQuery(v: string) {
      searchQuery = v;
    },
    get fileFilter() {
      return fileFilter;
    },
    set fileFilter(v: string) {
      fileFilter = v;
    },
    get loading() {
      return loading;
    },
    get error() {
      return error;
    },
    get pendingDeleteProjectId() {
      return pendingDeleteProjectId;
    },
    set pendingDeleteProjectId(v: string | null) {
      pendingDeleteProjectId = v;
    },
    clearError: () => {
      error = null;
    },
    pickDirectory: pickProjectDirectory,
    loadAll,
    selectProject,
    createNewProject,
    editProject,
    moveProjectOrder,
    confirmDeleteProject,
    linkExtraDirectory,
    unlinkExtraDirectory,
    expandDirectory,
    collapseDirectory,
    refreshExpandedDirectories,
    createResource,
    togglePinResource,
    deleteResource,
    addTask,
    toggleTaskCompleted,
    removeTask,
    revealDir,
    openExternalFile,
    openInTerminal,
    openInEditor,
    openUrlResource,
  };
}
