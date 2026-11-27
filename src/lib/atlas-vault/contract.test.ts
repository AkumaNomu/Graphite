import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { join, relative, sep } from "node:path";
import test from "node:test";

import {
  indexVaultFiles,
  isVaultRelativePath,
  preserveUnknownFields,
  resourceIdentity,
  validateManifest,
} from "./contract.ts";

test("resource identity is kind-qualified and remains stable when name changes", () => {
  const before = { kind: "page", id: "auth.login", name: "Login" };
  const after = { ...before, name: "Sign in" };
  assert.equal(resourceIdentity(before.kind, before.id), "page:auth.login");
  assert.equal(
    resourceIdentity(before.kind, before.id),
    resourceIdentity(after.kind, after.id),
  );
});

test("accepts the v1 blueprint manifest and rejects unsupported versions", () => {
  assert.equal(
    validateManifest({
      format: "graphite.blueprint",
      version: 1,
      id: "polebook",
      name: "Polebook",
    }),
    true,
  );
  assert.equal(
    validateManifest({
      format: "graphite.blueprint",
      version: 2,
      id: "polebook",
      name: "Polebook",
    }),
    false,
  );
});

test("indexes resources and typed references from standalone and collection files", () => {
  const index = indexVaultFiles(
    new Map([
      [
        "pages/login.resource.json",
        {
          kind: "page",
          id: "login",
          name: "Login",
          references: [{ kind: "component", id: "button", role: "uses" }],
        },
      ],
      [
        "collections/ui.collection.json",
        {
          kind: "collection",
          id: "ui",
          name: "UI",
          resources: [{ kind: "component", id: "button", name: "Button" }],
        },
      ],
    ]),
  );
  assert.equal(index.resources.size, 2);
  assert.deepEqual(index.references.get("page:login"), ["component:button"]);
  assert.deepEqual(index.reverseReferences.get("component:button"), [
    "page:login",
  ]);
  assert.equal(index.diagnostics.length, 0);
});

test("unsupported kinds stay indexed and produce read-only diagnostics", () => {
  const index = indexVaultFiles(
    new Map([
      ["other.json", { kind: "custom-widget", id: "x", name: "Widget" }],
    ]),
  );
  assert.ok(index.resources.has("custom-widget:x"));
  assert.equal(index.diagnostics[0]?.code, "UNSUPPORTED_RESOURCE_KIND");
});

test("diagnoses malformed resource envelopes and malformed collection members", () => {
  const index = indexVaultFiles(
    new Map([
      ["broken.json", { kind: "page", id: "home", name: " " }],
      [
        "collection.json",
        {
          kind: "collection",
          id: "pages",
          name: "Pages",
          resources: [{ kind: "page", id: "bad-member" }],
        },
      ],
    ]),
  );
  assert.equal(index.resources.size, 0);
  assert.equal(
    index.diagnostics.filter(
      (diagnostic) => diagnostic.code === "INVALID_RESOURCE",
    ).length,
    2,
  );
});

test("edits preserve fields unknown to the current registry", () => {
  const original = {
    kind: "page",
    id: "home",
    name: "Home",
    extension: { vendor: "kept" },
    props: { label: "Before", custom: { vendorField: true } },
  };
  const edited = preserveUnknownFields(original, {
    name: "Start",
    props: { label: "After" },
  });
  assert.deepEqual(edited.extension, { vendor: "kept" });
  assert.deepEqual(edited.props, {
    label: "After",
    custom: { vendorField: true },
  });
  assert.equal(edited.name, "Start");
});

test("vault relative paths reject traversal, roots, drive paths, and backslashes", () => {
  assert.equal(isVaultRelativePath("pages/home.json"), true);
  for (const value of [
    "../outside.json",
    "pages/../secret",
    "/root.json",
    "C:/root.json",
    "pages\\home.json",
    "./x.json",
  ]) {
    assert.equal(isVaultRelativePath(value), false, value);
  }
});

test("duplicate identities and unresolved references are diagnosed", () => {
  const index = indexVaultFiles(
    new Map([
      [
        "a.json",
        {
          kind: "page",
          id: "same",
          name: "A",
          references: [{ kind: "page", id: "missing" }],
        },
      ],
      ["b.json", { kind: "page", id: "same", name: "B" }],
    ]),
  );
  assert.ok(
    index.diagnostics.some((item) => item.code === "DUPLICATE_RESOURCE_ID"),
  );
  assert.ok(
    index.diagnostics.some((item) => item.code === "MISSING_REFERENCE"),
  );
});

test("representative vault derives a connected graph from source references", () => {
  const root = join(process.cwd(), "examples", "blueprint-vault");
  const files = new Map<string, unknown>();
  const visit = (directory: string): void => {
    for (const entry of readdirSync(directory, { withFileTypes: true })) {
      const path = join(directory, entry.name);
      if (entry.isDirectory() && entry.name !== ".graphite") visit(path);
      else if (
        entry.isFile() &&
        entry.name.endsWith(".json") &&
        entry.name !== "graphite.json"
      ) {
        const relativePath = relative(root, path).split(sep).join("/");
        files.set(relativePath, JSON.parse(readFileSync(path, "utf8")));
      }
    }
  };
  visit(root);
  const index = indexVaultFiles(files);
  assert.ok(index.resources.has("page:landing"));
  assert.ok(index.resources.has("page:sign-in"));
  assert.ok(index.resources.has("token:color.action.primary"));
  assert.ok(
    index.references
      .get("page:landing")
      ?.includes("component:bottom-navigation"),
  );
  assert.ok(
    index.reverseReferences.get("page:home")?.includes("page:registration"),
  );
  assert.equal(
    index.diagnostics.filter((item) => item.code === "MISSING_REFERENCE")
      .length,
    0,
  );
});
