import assert from "node:assert/strict";
import test from "node:test";
import type { BlueprintResource } from "../ipc/vault.ts";
import {
  deriveBehaviorDiagnostics,
  extractRoutePlaceholders,
  flowSpec,
  pagePathParams,
  pageQueryParams,
  pageRedirects,
  resourceDataDependencies,
  dataUseSites,
  componentVariantUseSites,
} from "./behaviorCore.ts";
import { pageStateSpecs } from "./pageSpecCore.ts";

function makeResource(
  kind: string,
  id: string,
  value: Record<string, unknown>,
): BlueprintResource {
  return {
    identity: `${kind}:${id}`,
    kind,
    id,
    name: String(value.name ?? id),
    relativePath: `${kind}s/${id}.json`,
    value: { kind, id, name: id, ...value },
    references: [],
    fingerprint: "fp",
    stale: false,
  };
}

test("extractRoutePlaceholders handles Next.js and colon/brace params", () => {
  assert.deepEqual(extractRoutePlaceholders("/events/[id]"), ["id"]);
  assert.deepEqual(extractRoutePlaceholders("/[[...path]]"), ["path"]);
  assert.deepEqual(extractRoutePlaceholders("/users/:userId/posts/{postId}"), [
    "userId",
    "postId",
  ]);
});

test("normalizes page params, redirects, and legacy/object states", () => {
  const pageVal = {
    route: "/events/[id]",
    pathParams: [{ name: "id", description: "Event UUID", custom: 1 }],
    queryParams: [
      {
        name: "view",
        allowedValues: ["all", "interested"],
        default: "all",
      },
    ],
    redirects: [
      {
        id: "anon-guard",
        condition: "!user",
        target: { kind: "page", id: "login" },
        paramMappings: { next: "/events/[id]" },
      },
    ],
    states: [
      "default",
      {
        id: "cancelled",
        label: "Cancelled",
        condition: "event.cancelled_at != null",
        summary: "Shows warning banner",
        affectedRowIds: ["save-btn"],
      },
    ],
  };

  assert.equal(pagePathParams(pageVal)[0]?.custom, 1);
  assert.deepEqual(pageQueryParams(pageVal)[0]?.allowedValues, [
    "all",
    "interested",
  ]);
  assert.equal(pageRedirects(pageVal)[0]?.target.id, "login");
  const states = pageStateSpecs(pageVal);
  assert.equal(states.length, 2);
  assert.equal(states[0]?.name, "default");
  assert.deepEqual(states[1]?.affectedRowIds, ["save-btn"]);
});

test("derives direct and indirect data dependencies and variant use sites", () => {
  const eventsPage = makeResource("page", "event-detail", {
    name: "Event Detail",
    route: "/events/[id]",
    data: [{ kind: "data", id: "campus-events", role: "reads" }],
    children: [
      {
        id: "save-instance",
        name: "Save Control",
        component: { kind: "component", id: "save-event-button" },
        variantId: "icon-only",
        visibilityCondition: "event.upcoming || event.interested",
      },
    ],
  });
  const saveEndpoint = makeResource("endpoint", "event-interest", {
    name: "POST /api/events/:id/interest",
    data: [{ kind: "data", id: "event-interests", role: "writes" }],
  });
  const saveFlow = makeResource("flow", "save-event", {
    name: "Save Event Flow",
    entryStepId: "click-save",
    steps: [
      {
        id: "click-save",
        label: "Click Save",
        page: { kind: "page", id: "event-detail" },
        rowId: "save-instance",
      },
      {
        id: "persist-interest",
        label: "Save to DB",
        endpoint: { kind: "endpoint", id: "event-interest" },
        data: [{ kind: "data", id: "event-interests", role: "writes" }],
        outcome: "success",
      },
    ],
    transitions: [{ from: "click-save", to: "persist-interest" }],
  });
  const dataSaved = makeResource("data", "event-interests", {
    name: "Saved Events",
  });
  const all = [eventsPage, saveEndpoint, saveFlow, dataSaved];

  const pageDeps = resourceDataDependencies(eventsPage, all);
  assert.ok(pageDeps.some((d) => d.id === "campus-events" && !d.indirect));
  assert.ok(pageDeps.some((d) => d.id === "event-interests" && d.indirect));

  const useSites = dataUseSites("data:event-interests", all);
  assert.equal(useSites.length, 2);

  const variantSites = componentVariantUseSites(
    "save-event-button",
    "icon-only",
    all,
  );
  assert.equal(variantSites.length, 1);
  assert.equal(
    variantSites[0]?.visibilityCondition,
    "event.upcoming || event.interested",
  );
});

test("deriveBehaviorDiagnostics catches route, query, flow, and composition errors and advisories", () => {
  const badPage = makeResource("page", "bad-page", {
    route: "/events/[id]",
    pathParams: [{ name: "other" }],
    queryParams: [
      { name: "kind", allowedValues: ["club", "social"], default: "all" },
    ],
    redirects: [{ target: { kind: "data", id: "x" } }],
    states: [{ id: "s1", name: "Broken", affectedRowIds: ["missing-row"] }],
    children: [],
  });
  const badFlow = makeResource("flow", "bad-flow", {
    entryStepId: "start",
    steps: [
      {
        id: "start",
        label: "Start",
        page: { kind: "page", id: "bad-page" },
        rowId: "missing-row",
      },
      {
        id: "write-ok",
        label: "Write OK",
        data: [{ kind: "data", id: "x", role: "writes" }],
        outcome: "success",
      },
      { id: "orphan", label: "Orphan" },
    ],
    transitions: [
      { from: "start", to: "write-ok" },
      { from: "start", to: "nonexistent" },
    ],
  });

  const diags = deriveBehaviorDiagnostics([badPage, badFlow]);
  const codes = new Set(diags.map((d) => d.code));
  assert.ok(codes.has("UNDECLARED_ROUTE_PARAM"));
  assert.ok(codes.has("UNUSED_PATH_PARAM"));
  assert.ok(codes.has("INVALID_QUERY_DEFAULT"));
  assert.ok(codes.has("INVALID_REFERENCE_KIND"));
  assert.ok(codes.has("MISSING_COMPOSITION_ROW"));
  assert.ok(codes.has("INVALID_FLOW_STEP_REF"));
  assert.ok(codes.has("UNREACHABLE_FLOW_STEP"));
  assert.ok(codes.has("UNSPECIFIED_WRITE_FAILURE"));

  const parsed = flowSpec(badFlow.value);
  assert.equal(parsed.steps.length, 3);
});
