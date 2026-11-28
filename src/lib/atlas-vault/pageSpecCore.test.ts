import assert from "node:assert/strict";
import test from "node:test";
import type { BlueprintResource } from "../ipc/vault.ts";
import {
  derivePageNavigation,
  derivePageSchematicBlocks,
  diagnosticSeverity,
  formatPageSpecificationExport,
  pageDataRequirements,
  pageFunctionalRequirements,
  pageLayoutHints,
  pageStateSpecs,
} from "./pageSpecCore.ts";

function makeResource(
  kind: string,
  id: string,
  name: string,
  value: Record<string, unknown>,
): BlueprintResource {
  return {
    identity: `${kind}:${id}`,
    kind,
    id,
    name,
    relativePath: `${id}.json`,
    fingerprint: "fp",
    stale: false,
    references: [],
    value: { kind, id, name, ...value },
  };
}

test("derivePageNavigation resolves transitive navigation through shared components", () => {
  const navbar = makeResource("component", "navbar", "Navbar", {
    children: [
      { id: "settings-btn", type: "button", props: { label: "Settings" } },
    ],
    interactions: [
      {
        source: "settings-btn",
        event: "activate",
        action: { type: "navigate", target: { kind: "page", id: "settings" } },
      },
    ],
  });
  const home = makeResource("page", "home", "Home", {
    route: "/",
    children: [{ id: "nav", component: { kind: "component", id: "navbar" } }],
  });
  const settings = makeResource("page", "settings", "Settings", {
    route: "/settings",
    children: [],
  });

  const homeNav = derivePageNavigation("page:home", [navbar, home, settings]);
  assert.equal(homeNav.outgoing.length, 1);
  assert.equal(homeNav.outgoing[0]?.identity, "page:settings");
  assert.equal(homeNav.outgoing[0]?.viaComponent, "Navbar");

  const settingsNav = derivePageNavigation("page:settings", [
    navbar,
    home,
    settings,
  ]);
  assert.equal(settingsNav.incoming.length, 1);
  assert.equal(settingsNav.incoming[0]?.identity, "page:home");
  assert.equal(settingsNav.incoming[0]?.viaComponent, "Navbar");
});

test("pageSpecCore extracts data, requirements, states, layout hints, schematic blocks, and export", () => {
  const page = makeResource("page", "checkout", "Checkout", {
    route: "/checkout",
    purpose: "Complete purchase",
    access: "authenticated",
    requires: [
      "cart.items",
      { path: "cart.total", description: "Order total" },
    ],
    requirements: [
      "Validate stock before payment",
      "Prevent duplicate submissions",
    ],
    states: [
      "default",
      {
        name: "empty",
        condition: "Cart is empty",
        summary: "Show catalog link",
      },
    ],
    children: [
      { id: "nav", type: "header", name: "Navbar" },
      {
        id: "main",
        type: "row",
        name: "Checkout split",
        layoutHints: {
          arrangement: "horizontal",
          responsive: "Stack on mobile",
        },
        children: [
          { id: "shipping", type: "section", name: "Shipping" },
          { id: "summary", type: "section", name: "Summary" },
        ],
      },
    ],
  });

  assert.deepEqual(pageDataRequirements(page.value), [
    "cart.items",
    "cart.total — Order total",
  ]);
  assert.deepEqual(pageFunctionalRequirements(page.value), [
    "Validate stock before payment",
    "Prevent duplicate submissions",
  ]);
  assert.equal(pageStateSpecs(page.value).length, 2);
  assert.equal(pageStateSpecs(page.value)[1]?.condition, "Cart is empty");
  assert.deepEqual(
    pageLayoutHints(page.value.children as unknown as Record<string, unknown>),
    {},
  );

  const schematic = derivePageSchematicBlocks(page, new Map());
  assert.equal(schematic.blocks[0]?.role, "bar");
  assert.equal(schematic.blocks[1]?.role, "split");

  const exported = formatPageSpecificationExport(page, [page]);
  assert.ok(exported.includes("route: /checkout"));
  assert.ok(exported.includes("Validate stock before payment"));
  assert.equal(diagnosticSeverity("MISSING_ERROR_STATE"), "advisory");
  assert.equal(diagnosticSeverity("UNDEFINED_INTERACTION"), "error");
});
