import assert from "node:assert/strict";
import test from "node:test";

import type { ProjectRecord, ProjectTaskRecord } from "../../lib/ipc/types.ts";
import {
  filterProjects,
  filterProjectTasks,
  isInternallyOpenableFile,
} from "./projectsCore.ts";

const sampleProjects: ProjectRecord[] = [
  {
    id: "p1",
    name: "Graphite",
    description: "Desktop workspace",
    color: null,
    icon: null,
    status: "active",
    pinned: true,
    sortOrder: 0,
    primaryDir: null,
    primaryDirExists: false,
    ignoredDirs: ["node_modules"],
    additionalDirs: [],
    createdAt: "2026-11-26T00:00:00Z",
    updatedAt: "2026-11-26T00:00:00Z",
  },
  {
    id: "p2",
    name: "Old Prototype",
    description: "Archived item",
    color: null,
    icon: null,
    status: "archived",
    pinned: false,
    sortOrder: 1,
    primaryDir: null,
    primaryDirExists: false,
    ignoredDirs: [],
    additionalDirs: [],
    createdAt: "2026-11-26T00:00:00Z",
    updatedAt: "2026-11-26T00:00:00Z",
  },
];

test("filterProjects excludes archived in default 'all' view and filters by query", () => {
  assert.deepEqual(
    filterProjects(sampleProjects, "all").map((p) => p.id),
    ["p1"],
  );
  assert.deepEqual(
    filterProjects(sampleProjects, "archived").map((p) => p.id),
    ["p2"],
  );
  assert.deepEqual(
    filterProjects(sampleProjects, "all", "desk").map((p) => p.id),
    ["p1"],
  );
});

test("filterProjectTasks and extension classifier behave predictably", () => {
  const tasks: ProjectTaskRecord[] = [
    {
      id: "t1",
      projectId: "p1",
      title: "Open",
      description: "",
      completed: false,
      priority: "normal",
      dueDate: null,
      createdAt: "2026-11-26T00:00:00Z",
      completedAt: null,
    },
    {
      id: "t2",
      projectId: "p1",
      title: "Done",
      description: "",
      completed: true,
      priority: "high",
      dueDate: null,
      createdAt: "2026-11-26T00:00:00Z",
      completedAt: "2026-11-26T01:00:00Z",
    },
  ];

  assert.equal(filterProjectTasks(tasks, "open").length, 1);
  assert.equal(filterProjectTasks(tasks, "completed").length, 1);
  assert.equal(isInternallyOpenableFile("md"), true);
  assert.equal(isInternallyOpenableFile("rs"), true);
  assert.equal(isInternallyOpenableFile("exe"), false);
});
