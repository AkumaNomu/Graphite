<script lang="ts">
  import { onMount } from "svelte";
  import type { FeatureViewProps } from "../../app/featureTypes.ts";
  import { workspaceIntent } from "../../app/workspaceIntent.svelte.ts";
  import Button from "../../components/Button.svelte";
  import ErrorState from "../../components/ErrorState.svelte";
  import LoadingState from "../../components/LoadingState.svelte";
  import type {
    ProjectStatus,
    ResourceKind,
    TaskPriority,
  } from "../../lib/ipc/types.ts";
  import { isInternallyOpenableFile } from "./projectsCore.ts";
  import { createProjectsController } from "./projects.svelte.ts";

  let { onNavigate }: FeatureViewProps = $props();
  const controller = createProjectsController();

  let activeSection = $state<"overview" | "files" | "resources" | "tasks">(
    "overview",
  );
  let showCreateForm = $state(false);
  let newName = $state("");
  let newDesc = $state("");
  let newPrimaryDir = $state("");

  let resTitle = $state("");
  let resTarget = $state("");
  let resKind = $state<ResourceKind>("file");

  let newTaskTitle = $state("");
  let newTaskPriority = $state<TaskPriority>("normal");
  let newTaskDue = $state("");

  onMount(async () => {
    const requestedId = workspaceIntent.consumeSelectProject();
    await controller.loadAll(requestedId);
  });

  $effect(() => {
    const nextId = workspaceIntent.pendingProjectId;
    if (nextId) {
      const consumed = workspaceIntent.consumeSelectProject();
      if (consumed) {
        void controller.selectProject(consumed);
      }
    }
  });

  function openInDocuments(path: string): void {
    workspaceIntent.requestOpenDocument(path);
    onNavigate("documents");
  }

  async function submitCreateProject(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (!newName.trim()) return;
    await controller.createNewProject({
      name: newName,
      description: newDesc,
      ...(newPrimaryDir.trim() ? { primaryDir: newPrimaryDir.trim() } : {}),
    });
    newName = "";
    newDesc = "";
    newPrimaryDir = "";
    showCreateForm = false;
  }

  async function submitAddResource(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (!resTitle.trim() || !resTarget.trim()) return;
    await controller.createResource({
      kind: resKind,
      title: resTitle,
      target: resTarget,
    });
    resTitle = "";
    resTarget = "";
  }

  async function submitAddTask(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (!newTaskTitle.trim()) return;
    await controller.addTask({
      title: newTaskTitle,
      priority: newTaskPriority,
      ...(newTaskDue.trim() ? { dueDate: newTaskDue.trim() } : {}),
    });
    newTaskTitle = "";
    newTaskDue = "";
  }
</script>

<div class="projects-layout">
  <aside class="projects-list-pane" aria-label="Projects list">
    <div class="pane-header">
      <h2>Projects</h2>
      <Button
        variant="primary"
        size="sm"
        onclick={() => (showCreateForm = !showCreateForm)}
      >
        {showCreateForm ? "Close" : "+ New"}
      </Button>
    </div>

    <div class="filter-bar">
      <input
        type="search"
        class="text-input"
        placeholder="Filter projects…"
        bind:value={controller.searchQuery}
      />
      <select class="select-input" bind:value={controller.statusFilter}>
        <option value="all">Active &amp; Open</option>
        <option value="active">Active</option>
        <option value="planned">Planned</option>
        <option value="paused">Paused</option>
        <option value="completed">Completed</option>
        <option value="archived">Archived</option>
      </select>
    </div>

    {#if showCreateForm}
      <form class="create-form" onsubmit={(e) => void submitCreateProject(e)}>
        <input
          type="text"
          class="text-input"
          placeholder="Project name"
          required
          bind:value={newName}
        />
        <input
          type="text"
          class="text-input"
          placeholder="Short description (optional)"
          bind:value={newDesc}
        />
        <div class="dir-picker-row">
          <input
            type="text"
            class="text-input"
            placeholder="Primary folder (optional)"
            bind:value={newPrimaryDir}
          />
          <Button
            type="button"
            variant="secondary"
            size="sm"
            onclick={async () => {
              const p = await controller.pickDirectory();
              if (p) newPrimaryDir = p;
            }}
          >
            Browse
          </Button>
        </div>
        <Button type="submit" variant="primary" size="sm">Create Project</Button
        >
      </form>
    {/if}

    {#if controller.loading && controller.projects.length === 0}
      <LoadingState label="Loading projects…" />
    {:else if controller.visibleProjects.length === 0}
      <p class="muted-note">No matching projects yet.</p>
    {:else}
      <ul class="project-items">
        {#each controller.visibleProjects as project, idx (project.id)}
          <li class:is-selected={project.id === controller.activeProject?.id}>
            <button
              type="button"
              class="project-row-btn"
              onclick={() => void controller.selectProject(project.id)}
            >
              <span class="project-row-title">
                {#if project.pinned}<span class="pin-badge">★</span>{/if}
                {project.name}
              </span>
              <span class="project-row-status">{project.status}</span>
            </button>
            <div class="project-row-order">
              {#if idx > 0}
                <button
                  type="button"
                  class="mini-btn"
                  title="Move up"
                  onclick={() => void controller.moveProjectOrder(idx, -1)}
                >
                  ↑
                </button>
              {/if}
              {#if idx < controller.visibleProjects.length - 1}
                <button
                  type="button"
                  class="mini-btn"
                  title="Move down"
                  onclick={() => void controller.moveProjectOrder(idx, 1)}
                >
                  ↓
                </button>
              {/if}
            </div>
          </li>
        {/each}
      </ul>
    {/if}
  </aside>

  <section class="project-detail-pane">
    {#if controller.error}
      <ErrorState
        error={controller.error}
        title="Project operation failed"
        primaryLabel="Dismiss"
        onPrimary={() => controller.clearError()}
      />
    {/if}

    {#if !controller.activeProject}
      <div class="card">
        <h3>Select or create a project</h3>
        <p class="muted-note">
          Organize local folders, Markdown documents, external links, and tasks
          without forcing a Git repo or copying files.
        </p>
      </div>
    {:else}
      {@const proj = controller.activeProject}
      <header class="detail-header">
        <div>
          <h3>{proj.name}</h3>
          {#if proj.description}
            <p class="muted-note">{proj.description}</p>
          {/if}
        </div>

        <div class="detail-actions">
          {#if proj.primaryDir && proj.primaryDirExists}
            <Button
              variant="secondary"
              size="sm"
              onclick={() => void controller.openInTerminal(proj.id)}
            >
              Open Terminal
            </Button>
            <Button
              variant="secondary"
              size="sm"
              onclick={() => void controller.openInEditor(proj.id)}
            >
              Open Editor
            </Button>
          {/if}

          <select
            class="select-input"
            aria-label="Project status"
            value={proj.status}
            onchange={(e) =>
              void controller.editProject(proj.id, {
                status: (e.target as HTMLSelectElement).value as ProjectStatus,
              })}
          >
            <option value="active">Active</option>
            <option value="planned">Planned</option>
            <option value="paused">Paused</option>
            <option value="completed">Completed</option>
            <option value="archived">Archived</option>
          </select>

          <Button
            variant="secondary"
            size="sm"
            onclick={() =>
              void controller.editProject(proj.id, { pinned: !proj.pinned })}
          >
            {proj.pinned ? "Unpin" : "Pin"}
          </Button>

          {#if proj.status === "archived"}
            <Button
              variant="secondary"
              size="sm"
              onclick={() =>
                void controller.editProject(proj.id, { status: "active" })}
            >
              Restore
            </Button>
          {:else}
            <Button
              variant="ghost"
              size="sm"
              onclick={() =>
                void controller.editProject(proj.id, { status: "archived" })}
            >
              Archive
            </Button>
          {/if}

          <Button
            variant="ghost"
            size="sm"
            onclick={() => (controller.pendingDeleteProjectId = proj.id)}
          >
            Delete
          </Button>
        </div>
      </header>

      {#if controller.pendingDeleteProjectId === proj.id}
        <div class="confirm-banner" role="alert">
          <span>
            Delete project <strong>{proj.name}</strong> from Graphite? Linked files
            and folders on disk will NOT be deleted.
          </span>
          <div class="detail-actions">
            <Button
              variant="primary"
              size="sm"
              onclick={() => void controller.confirmDeleteProject(proj.id)}
            >
              Confirm Delete
            </Button>
            <Button
              variant="secondary"
              size="sm"
              onclick={() => (controller.pendingDeleteProjectId = null)}
            >
              Cancel
            </Button>
          </div>
        </div>
      {/if}

      <div class="subnav" role="tablist">
        {#each ["overview", "files", "resources", "tasks"] as tab (tab)}
          <Button
            variant={activeSection === tab ? "primary" : "ghost"}
            size="sm"
            onclick={() =>
              (activeSection = tab as
                "overview" | "files" | "resources" | "tasks")}
          >
            {tab[0]?.toUpperCase()}{tab.slice(1)}
          </Button>
        {/each}
      </div>

      {#if activeSection === "overview"}
        <div class="overview-grid">
          <div class="card">
            <h4>Directories</h4>
            {#if proj.primaryDir}
              <div class="dir-entry">
                <span class="mono">{proj.primaryDir}</span>
                {#if !proj.primaryDirExists}
                  <span class="warn-tag">Missing</span>
                {:else}
                  <Button
                    variant="ghost"
                    size="sm"
                    onclick={() => void controller.revealDir(proj.primaryDir!)}
                  >
                    Reveal
                  </Button>
                {/if}
              </div>
            {:else}
              <p class="muted-note">No primary directory linked.</p>
            {/if}

            {#each proj.additionalDirs as extra (extra.id)}
              <div class="dir-entry">
                <span class="mono">{extra.path}</span>
                {#if !extra.exists}
                  <span class="warn-tag">Missing</span>
                {:else}
                  <Button
                    variant="ghost"
                    size="sm"
                    onclick={() => void controller.revealDir(extra.path)}
                  >
                    Reveal
                  </Button>
                {/if}
                <Button
                  variant="ghost"
                  size="sm"
                  onclick={() => void controller.unlinkExtraDirectory(extra.id)}
                >
                  Unlink
                </Button>
              </div>
            {/each}

            <Button
              variant="secondary"
              size="sm"
              onclick={() => void controller.linkExtraDirectory()}
            >
              + Link Directory
            </Button>
          </div>

          <div class="card">
            <h4>Pinned Resources ({controller.pinnedResources.length})</h4>
            {#if controller.pinnedResources.length === 0}
              <p class="muted-note">No pinned resources yet.</p>
            {:else}
              <ul class="simple-list">
                {#each controller.pinnedResources as res (res.id)}
                  <li>
                    <span>{res.title}</span>
                    {#if !res.exists}
                      <span class="warn-tag">Missing</span>
                    {/if}
                  </li>
                {/each}
              </ul>
            {/if}
          </div>

          <div class="card">
            <h4>
              Open Tasks ({controller.tasks.filter((t) => !t.completed).length})
            </h4>
            <ul class="simple-list">
              {#each controller.tasks
                .filter((t) => !t.completed)
                .slice(0, 5) as task (task.id)}
                <li>{task.title} ({task.priority})</li>
              {:else}
                <li class="muted-note">No open tasks.</li>
              {/each}
            </ul>
          </div>

          <div class="card">
            <h4>Recent Activity</h4>
            <ul class="simple-list">
              {#each controller.activity.slice(0, 6) as act (act.id)}
                <li>
                  <span>{act.summary}</span>
                </li>
              {:else}
                <li class="muted-note">No recorded activity yet.</li>
              {/each}
            </ul>
          </div>
        </div>
      {:else if activeSection === "files"}
        <div class="card">
          <div class="dir-picker-row">
            <input
              type="search"
              class="text-input"
              placeholder="Filter filenames…"
              bind:value={controller.fileFilter}
            />
            <Button
              variant="secondary"
              size="sm"
              onclick={() => void controller.refreshExpandedDirectories()}
            >
              Refresh
            </Button>
          </div>

          {#if !proj.primaryDir && proj.additionalDirs.length === 0}
            <p class="muted-note">Link a project directory to browse files.</p>
          {:else}
            {#each [proj.primaryDir, ...proj.additionalDirs.map((d) => d.path)].filter(Boolean) as rootDir (rootDir)}
              {@const dirPath = rootDir!}
              <div class="dir-section">
                <div class="dir-entry">
                  <button
                    type="button"
                    class="folder-toggle"
                    onclick={() =>
                      controller.expandedDirs[dirPath]
                        ? controller.collapseDirectory(dirPath)
                        : void controller.expandDirectory(dirPath)}
                  >
                    {controller.expandedDirs[dirPath] ? "▾" : "▸"}
                    {dirPath}
                  </button>
                  <Button
                    variant="ghost"
                    size="sm"
                    onclick={() => void controller.revealDir(dirPath)}
                  >
                    Reveal
                  </Button>
                </div>

                {#if controller.expandedDirs[dirPath]}
                  <ul class="tree-list">
                    {#each controller.expandedDirs[dirPath] ?? [] as entry (entry.path)}
                      <li>
                        {#if entry.isDir}
                          <button
                            type="button"
                            class="folder-toggle"
                            onclick={() =>
                              controller.expandedDirs[entry.path]
                                ? controller.collapseDirectory(entry.path)
                                : void controller.expandDirectory(entry.path)}
                          >
                            {controller.expandedDirs[entry.path] ? "▾" : "▸"}
                            {entry.name}/
                          </button>
                        {:else}
                          <span class="mono">{entry.name}</span>
                          {#if isInternallyOpenableFile(entry.extension)}
                            <Button
                              variant="ghost"
                              size="sm"
                              onclick={() => openInDocuments(entry.path)}
                            >
                              Open
                            </Button>
                          {:else}
                            <Button
                              variant="ghost"
                              size="sm"
                              onclick={() =>
                                void controller.openExternalFile(entry.path)}
                            >
                              Open External
                            </Button>
                          {/if}
                        {/if}
                      </li>
                    {/each}
                  </ul>
                {/if}
              </div>
            {/each}
          {/if}
        </div>
      {:else if activeSection === "resources"}
        <div class="card">
          <form class="inline-form" onsubmit={(e) => void submitAddResource(e)}>
            <select class="select-input" bind:value={resKind}>
              <option value="file">File</option>
              <option value="markdown">Markdown</option>
              <option value="directory">Directory</option>
              <option value="url">URL</option>
              <option value="github">GitHub</option>
            </select>
            <input
              type="text"
              class="text-input"
              placeholder="Title"
              required
              bind:value={resTitle}
            />
            <input
              type="text"
              class="text-input"
              placeholder="Path or https://..."
              required
              bind:value={resTarget}
            />
            <Button type="submit" variant="primary" size="sm">Add</Button>
          </form>

          <ul class="simple-list">
            {#each controller.resources as res (res.id)}
              <li class="resource-row">
                <div>
                  <strong>{res.title}</strong>
                  <span class="badge">{res.kind}</span>
                  {#if !res.exists}<span class="warn-tag">Missing</span>{/if}
                  <div class="mono muted-note">{res.target}</div>
                </div>
                <div class="detail-actions">
                  {#if res.kind === "markdown" || res.kind === "file"}
                    <Button
                      variant="ghost"
                      size="sm"
                      onclick={() => openInDocuments(res.target)}
                    >
                      Open
                    </Button>
                  {:else if res.kind === "url" || res.kind === "github"}
                    <Button
                      variant="ghost"
                      size="sm"
                      onclick={() =>
                        void controller.openUrlResource(res.target)}
                    >
                      Open URL
                    </Button>
                  {/if}
                  <Button
                    variant="ghost"
                    size="sm"
                    onclick={() =>
                      void controller.togglePinResource(res.id, !res.pinned)}
                  >
                    {res.pinned ? "Unpin" : "Pin"}
                  </Button>
                  <Button
                    variant="ghost"
                    size="sm"
                    onclick={() => void controller.deleteResource(res.id)}
                  >
                    Remove
                  </Button>
                </div>
              </li>
            {:else}
              <li class="muted-note">No resources attached.</li>
            {/each}
          </ul>
        </div>
      {:else if activeSection === "tasks"}
        <div class="card">
          <div class="dir-picker-row">
            <select class="select-input" bind:value={controller.taskFilter}>
              <option value="all">All tasks</option>
              <option value="open">Open</option>
              <option value="completed">Completed</option>
            </select>
          </div>

          <form class="inline-form" onsubmit={(e) => void submitAddTask(e)}>
            <input
              type="text"
              class="text-input"
              placeholder="New task title"
              required
              bind:value={newTaskTitle}
            />
            <select class="select-input" bind:value={newTaskPriority}>
              <option value="low">Low</option>
              <option value="normal">Normal</option>
              <option value="high">High</option>
            </select>
            <input type="date" class="select-input" bind:value={newTaskDue} />
            <Button type="submit" variant="primary" size="sm">Add Task</Button>
          </form>

          <ul class="simple-list">
            {#each controller.visibleTasks as task (task.id)}
              <li class="resource-row">
                <label class="task-check">
                  <input
                    type="checkbox"
                    checked={task.completed}
                    onchange={() => void controller.toggleTaskCompleted(task)}
                  />
                  <span class:is-done={task.completed}>{task.title}</span>
                  <span class="badge">{task.priority}</span>
                  {#if task.dueDate}
                    <span class="muted-note">Due {task.dueDate}</span>
                  {/if}
                </label>
                <Button
                  variant="ghost"
                  size="sm"
                  onclick={() => void controller.removeTask(task.id)}
                >
                  Delete
                </Button>
              </li>
            {:else}
              <li class="muted-note">No matching tasks.</li>
            {/each}
          </ul>
        </div>
      {/if}
    {/if}
  </section>
</div>

<style>
  .projects-layout {
    display: grid;
    grid-template-columns: 16rem minmax(0, 1fr);
    gap: var(--space-4);
    align-items: start;
  }

  .projects-list-pane,
  .card {
    background-color: var(--color-bg-surface);
    border: var(--border-subtle);
    border-radius: var(--radius-md);
    padding: var(--space-4);
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .pane-header,
  .detail-header,
  .dir-entry,
  .resource-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
  }

  .pane-header h2,
  .detail-header h3,
  .card h4 {
    margin: 0;
  }

  .filter-bar,
  .create-form {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .dir-picker-row,
  .inline-form,
  .detail-actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    align-items: center;
  }

  .text-input,
  .select-input {
    padding: var(--space-1) var(--space-2);
    border: var(--border-strong);
    border-radius: var(--radius-sm);
    background-color: var(--color-bg-canvas);
    color: var(--color-text-primary);
    font-size: var(--text-xs);
    min-width: 0;
    flex: 1;
  }

  .select-input {
    flex: 0 0 auto;
  }

  .project-items,
  .simple-list,
  .tree-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .project-items li {
    display: flex;
    align-items: center;
    border: var(--border-subtle);
    border-radius: var(--radius-sm);
    background-color: var(--color-bg-canvas);
  }

  .project-items li.is-selected {
    border-color: var(--color-accent);
    background-color: var(--color-bg-elevated);
  }

  .project-row-btn {
    flex: 1;
    border: none;
    background: transparent;
    padding: var(--space-2);
    text-align: left;
    display: flex;
    flex-direction: column;
    gap: 0.125rem;
    color: var(--color-text-primary);
  }

  .project-row-title {
    font-size: var(--text-sm);
    font-weight: var(--weight-medium);
  }

  .project-row-status {
    font-size: var(--text-xs);
    color: var(--color-text-muted);
  }

  .project-row-order {
    display: flex;
    padding-right: var(--space-1);
  }

  .mini-btn,
  .folder-toggle {
    border: none;
    background: transparent;
    color: var(--color-text-secondary);
    font-size: var(--text-xs);
    padding: 0.125rem var(--space-1);
    text-align: left;
  }

  .project-detail-pane {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    min-width: 0;
  }

  .subnav {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
  }

  .overview-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(16rem, 1fr));
    gap: var(--space-4);
  }

  .confirm-banner {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    padding: var(--space-3);
    border: var(--border-strong);
    border-radius: var(--radius-sm);
    background-color: var(--color-status-warning-bg);
    font-size: var(--text-xs);
  }

  .tree-list {
    padding-left: var(--space-4);
    margin-top: var(--space-1);
  }

  .tree-list li {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    font-size: var(--text-xs);
  }

  .task-check {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    font-size: var(--text-sm);
  }

  .is-done {
    text-decoration: line-through;
    color: var(--color-text-muted);
  }

  .badge,
  .warn-tag {
    font-size: var(--text-xs);
    padding: 0.1rem var(--space-1);
    border-radius: var(--radius-sm);
    background-color: var(--color-bg-subtle);
    color: var(--color-text-secondary);
  }

  .warn-tag {
    background-color: var(--color-status-warning-bg);
    color: var(--color-status-warning);
  }

  .pin-badge {
    color: var(--color-accent);
  }

  .mono {
    font-family: var(--font-mono);
    font-size: var(--text-xs);
    word-break: break-all;
  }

  .muted-note {
    font-size: var(--text-xs);
    color: var(--color-text-muted);
  }

  @media (max-width: 820px) {
    .projects-layout {
      grid-template-columns: 1fr;
    }
  }
</style>
