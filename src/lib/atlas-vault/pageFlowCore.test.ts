import assert from "node:assert/strict";
import test from "node:test";
import type { BlueprintResource } from "../ipc/vault.ts";
import { projectPageFlow } from "./pageFlowCore.ts";

function page(
  id: string,
  name: string,
  children: readonly Record<string, unknown>[] = [],
  interactions: readonly Record<string, unknown>[] = [],
): BlueprintResource {
  return {
    identity: "page:" + id,
    kind: "page",
    id,
    name,
    relativePath: "pages/" + id + ".json",
    value: { id, name, children, interactions },
    fingerprint: "",
    stale: false,
    references: [],
  };
}

const navigate = (id: string) => ({
  type: "navigate",
  target: { kind: "page", id },
});

const pages = [
  page(
    "landing",
    "Landing",
    [
      {
        id: "sign-in",
        type: "button",
        props: { label: "Sign in" },
        action: navigate("sign-in"),
      },
      { id: "register", type: "button", action: navigate("registration") },
      { id: "search", type: "button", action: navigate("search") },
    ],
    [{ source: "sign-in", action: navigate("sign-in") }],
  ),
  page(
    "sign-in",
    "Sign in",
    [{ id: "form", type: "form" }],
    [
      {
        source: "form",
        action: { type: "request", onSuccess: navigate("home") },
      },
    ],
  ),
  page(
    "registration",
    "Registration",
    [{ id: "form", type: "form" }],
    [
      {
        source: "form",
        action: { type: "request", onSuccess: navigate("home") },
      },
    ],
  ),
  page("home", "Home"),
  page("search", "Search"),
  page("profile", "Profile"),
  page("settings", "Settings"),
];

test("entry layout projects button and form-success wires without duplicate declarations", () => {
  const flow = projectPageFlow(pages, "page:landing", {});
  assert.equal(flow.entry, "page:landing");
  assert.equal(flow.nodes.length, 7);
  assert.equal(flow.edges.length, 5);
  const landing = flow.nodes.find((node) => node.page.id === "landing")!;
  const signIn = flow.nodes.find((node) => node.page.id === "sign-in")!;
  const home = flow.nodes.find((node) => node.page.id === "home")!;
  assert.ok(landing.x < signIn.x && signIn.x < home.x);
  assert.deepEqual(
    flow.edges
      .filter((edge) => edge.target === "page:home")
      .map((edge) => edge.conditional),
    [true, true],
  );
  const action = landing.rows.find((row) => row.id === "sign-in")!;
  const connection = flow.edges.find(
    (edge) => edge.label === "Sign in → Sign in",
  )!;
  assert.ok(
    connection.path.startsWith("M 305 " + (landing.y + action.y) + " "),
  );
});

test("positions remain authoritative when a page is moved", () => {
  const position = { x: 680, y: 288 };
  const flow = projectPageFlow(pages, "page:landing", {
    "page:landing": position,
  });
  const landing = flow.nodes.find((node) => node.page.id === "landing")!;
  assert.equal(landing.x, position.x);
  assert.equal(landing.y, position.y);
  assert.ok(
    flow.edges.some(
      (edge) =>
        edge.source === landing.page.identity && edge.path.startsWith("M 931 "),
    ),
  );
});

test("projects navigation in ordered sequences and conditional branches", () => {
  const flow = projectPageFlow(
    [
      page(
        "start",
        "Start",
        [{ id: "action", type: "button" }],
        [
          {
            source: "action",
            action: {
              type: "sequence",
              actions: [
                navigate("one"),
                {
                  type: "branch",
                  then: [navigate("two")],
                  else: { type: "request", onError: [navigate("three")] },
                },
              ],
            },
          },
        ],
      ),
      page("one", "One"),
      page("two", "Two"),
      page("three", "Three"),
    ],
    "page:start",
    {},
  );
  assert.deepEqual(
    flow.edges.map(({ target, conditional }) => [target, conditional]),
    [
      ["page:one", false],
      ["page:two", true],
      ["page:three", true],
    ],
  );
});
