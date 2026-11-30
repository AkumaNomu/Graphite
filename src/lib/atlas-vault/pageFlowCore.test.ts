import assert from "node:assert/strict";
import test from "node:test";
import type { BlueprintResource } from "../ipc/vault.ts";
import { PAGE_FLOW_WIDTH, projectPageFlow } from "./pageFlowCore.ts";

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

test("expanded collection previews its named nested item template", () => {
  const home = page("home", "Home", [
    {
      id: "feed",
      type: "collection",
      sourceLabel: "Posts",
      order: "newestFirst",
      itemTemplate: {
        id: "item",
        name: "Post card",
        children: [
          { id: "author", type: "heading", props: { text: "Author" } },
          {
            id: "group",
            type: "group",
            children: [
              { id: "content", type: "text", props: { text: "Content" } },
            ],
          },
        ],
      },
    },
  ]);
  const expanded = projectPageFlow(
    [home],
    undefined,
    {},
    { [JSON.stringify(["page:home", "feed"])]: true },
  ).nodes[0]!.rows;
  assert.deepEqual(
    expanded.map((row) => [row.label, row.depth]),
    [
      ["feed", 0],
      ["Post card", 1],
      ["Author", 2],
      ["group", 2],
      ["Content", 3],
    ],
  );
  assert.equal(expanded[2]!.templateOwner, "feed");
  assert.equal(
    projectPageFlow([home], undefined, {}, {}).nodes[0]!.rows.length,
    1,
  );
});

test("collection template instance retains inherited and page-owned wires when expanded or collapsed", () => {
  const component: BlueprintResource = {
    ...page("post", "Post"),
    identity: "component:post",
    kind: "component",
    value: {
      children: [
        {
          id: "root",
          type: "group",
          children: [
            {
              id: "open",
              type: "button",
              props: { label: "Open post" },
              action: navigate("detail"),
            },
          ],
        },
      ],
    },
  };
  const home = page(
    "home",
    "Home",
    [
      {
        id: "feed",
        type: "collection",
        itemTemplate: {
          id: "item",
          name: "Post",
          children: [
            {
              id: "post-instance",
              component: { kind: "component", id: "post" },
            },
          ],
        },
      },
    ],
    [{ sourcePath: ["post-instance", "open"], action: navigate("other") }],
  );
  const resources = [
    home,
    component,
    page("detail", "Detail"),
    page("other", "Other"),
  ];
  const expanded = projectPageFlow(
    resources,
    undefined,
    {},
    { [JSON.stringify(["page:home", "feed"])]: true },
  ).nodes.find((node) => node.page.id === "home")!.rows;
  const action = expanded.find((row) => row.label === "Open post")!;
  assert.equal(action.instanceOwner, "post-instance");
  assert.deepEqual(action.instancePath, ["post-instance", "open"]);
  assert.deepEqual(
    action.destinations.map((item) => item.target),
    ["page:detail", "page:other"],
  );
  const collapsed = projectPageFlow(resources, undefined, {}, {}).nodes.find(
    (node) => node.page.id === "home",
  )!.rows;
  assert.deepEqual(
    collapsed[0]!.destinations.map((item) => item.target),
    ["page:detail", "page:other"],
  );
});

test("each instance previews its selected variant and missing variants fall back to base", () => {
  const component: BlueprintResource = {
    ...page("card", "Card"),
    identity: "component:card",
    kind: "component",
    value: {
      composition: [
        { id: "title", name: "Title" },
        { id: "body", name: "Body" },
      ],
      variants: [
        {
          id: "event",
          name: "Event",
          edits: [
            { type: "update", target: "title", label: "Event title" },
            { type: "hide", target: "body" },
          ],
        },
      ],
    },
  };
  const home = page("home", "Home", [
    {
      id: "first",
      component: { kind: "component", id: "card" },
      variantId: "event",
    },
    {
      id: "second",
      component: { kind: "component", id: "card" },
      variantId: "missing",
    },
  ]);
  const rows = projectPageFlow(
    [home, component],
    undefined,
    {},
    {
      [JSON.stringify(["page:home", "first"])]: true,
      [JSON.stringify(["page:home", "second"])]: true,
    },
  ).nodes[0]!.rows;
  assert.deepEqual(
    rows.map((row) => row.label),
    ["Card", "Event title", "Card", "Title", "Body"],
  );
  assert.equal(rows[1]!.instanceOwner, "first");
  assert.match(rows[2]!.summary, /Missing variant: missing/);
  assert.notEqual(rows[1]!.id, rows[3]!.id);
});

test("variant actions project distinct page routes and can clear inherited routes", () => {
  const component: BlueprintResource = {
    ...page("navigation", "Navigation"),
    identity: "component:navigation",
    kind: "component",
    value: {
      children: [
        {
          id: "link",
          type: "button",
          name: "Navigation item",
          action: navigate("home"),
        },
      ],
      variants: [
        {
          id: "info",
          name: "Info",
          edits: [{ type: "action", target: "link", action: navigate("info") }],
        },
        {
          id: "account",
          name: "Account",
          edits: [{ type: "action", target: "link", action: null }],
        },
      ],
    },
  };
  const home = page(
    "home",
    "Home",
    ["home", "info", "account"].map((variantId) => ({
      id: variantId,
      component: { kind: "component", id: "navigation" },
      variantId,
    })),
  );
  const rows = projectPageFlow(
    [home, component],
    undefined,
    {},
    Object.fromEntries(
      ["home", "info", "account"].map((id) => [
        JSON.stringify(["page:home", id]),
        true,
      ]),
    ),
  ).nodes[0]!.rows;
  assert.deepEqual(
    rows
      .filter((row) => row.instanceOwner)
      .map((row) => [
        row.instanceOwner,
        row.destinations.map((destination) => destination.target),
      ]),
    [
      ["home", ["page:home"]],
      ["info", ["page:info"]],
      ["account", []],
    ],
  );
});

test("projects reusable actions separately per occurrence and anchors collapsed wires", () => {
  const component: BlueprintResource = {
    ...page("nav", "Nav"),
    identity: "component:nav",
    kind: "component",
    value: {
      children: [
        {
          id: "search",
          type: "button",
          props: { label: "Search" },
          action: navigate("search"),
        },
      ],
      interactions: [{ source: "search", action: navigate("search") }],
    },
  };
  const home = page(
    "home",
    "Home",
    [
      { id: "first", component: { kind: "component", id: "nav" } },
      { id: "second", component: { kind: "component", id: "nav" } },
    ],
    [{ sourcePath: ["second", "search"], action: navigate("other") }],
  );
  const result = projectPageFlow(
    [home, page("search", "Search"), page("other", "Other"), component],
    undefined,
    {},
    { [JSON.stringify(["page:home", "first"])]: true },
  );
  const rows = result.nodes.find((node) => node.page.id === "home")!.rows;
  assert.deepEqual(
    rows.map((row) => [
      row.label,
      row.destinations.map((destination) => destination.target),
    ]),
    [
      ["Nav", []],
      ["Search", ["page:search"]],
      ["Nav", ["page:search", "page:other"]],
    ],
  );
  assert.equal(
    result.edges.filter((edge) => edge.source === "page:home").length,
    3,
  );
  const nested = page("nested", "Nested", [
    {
      id: "section",
      type: "section",
      children: [{ id: "nav", component: { kind: "component", id: "nav" } }],
    },
  ]);
  const collapsed = projectPageFlow(
    [nested, page("search", "Search"), component],
    undefined,
    {},
    {},
  ).nodes.find((node) => node.page.id === "nested")!.rows;
  assert.deepEqual(
    collapsed[0]!.destinations.map((destination) => destination.target),
    ["page:search"],
  );
});

test("summarizes a collection source and ordering on its row", () => {
  const projected = projectPageFlow(
    [
      page("home", "Home", [
        {
          id: "feed",
          type: "collection",
          name: "Feed",
          sourceLabel: "Posts",
          order: "newestFirst",
          itemTemplate: { id: "item", name: "Item", children: [] },
        },
      ]),
    ],
    undefined,
    {},
  );
  assert.equal(
    projected.nodes[0]?.rows[0]?.summary,
    "Feed · Posts · Newest first",
  );
});

test("resolves nested component source paths and bounds cycles", () => {
  const inner: BlueprintResource = {
    ...page("inner", "Inner"),
    identity: "component:inner",
    kind: "component",
    value: {
      children: [
        {
          id: "action",
          type: "button",
          props: { label: "Open" },
          action: navigate("search"),
        },
        { id: "cycle", component: { kind: "component", id: "outer" } },
      ],
    },
  };
  const outer: BlueprintResource = {
    ...page("outer", "Outer"),
    identity: "component:outer",
    kind: "component",
    value: {
      children: [
        { id: "inside", component: { kind: "component", id: "inner" } },
      ],
      interactions: [
        { sourcePath: ["inside", "action"], action: navigate("shared") },
      ],
    },
  };
  const home = page(
    "home",
    "Home",
    [
      { id: "one", component: { kind: "component", id: "outer" } },
      { id: "two", component: { kind: "component", id: "outer" } },
    ],
    [{ sourcePath: ["one", "inside", "action"], action: navigate("other") }],
  );
  const expanded = projectPageFlow(
    [
      home,
      inner,
      outer,
      page("search", "Search"),
      page("other", "Other"),
      page("shared", "Shared"),
    ],
    undefined,
    {},
    { [JSON.stringify(["page:home", "one"])]: true },
  ).nodes.find((node) => node.page.id === "home")!.rows;
  assert.deepEqual(
    expanded
      .find((row) => row.label === "Open")!
      .destinations.map((item) => item.target),
    ["page:search", "page:shared", "page:other"],
  );
  assert.ok(expanded.some((row) => row.summary.includes("Component cycle")));
  assert.deepEqual(
    expanded
      .find((row) => row.id === "two")!
      .destinations.map((item) => item.target),
    ["page:search", "page:shared"],
  );
  assert.ok(expanded.length < 10);
});

test("occurrence action bindings replace the matching default but retain explicit page rules", () => {
  const component: BlueprintResource = {
    ...page("button", "Button"),
    identity: "component:button",
    kind: "component",
    value: {
      children: [{ id: "open", type: "button", action: navigate("default") }],
    },
  };
  const home = page(
    "home",
    "Home",
    [
      {
        id: "bound",
        component: { kind: "component", id: "button" },
        actionBindings: [
          { sourcePath: ["open"], event: "click", action: navigate("bound") },
        ],
      },
      { id: "normal", component: { kind: "component", id: "button" } },
    ],
    [{ sourcePath: ["bound", "open"], action: navigate("explicit") }],
  );
  const result = projectPageFlow(
    [
      home,
      component,
      page("default", "Default"),
      page("bound", "Bound"),
      page("explicit", "Explicit"),
    ],
    undefined,
    {},
    { [JSON.stringify(["page:home", "bound"])]: true },
  );
  const rows = result.nodes.find((node) => node.page.id === "home")!.rows;
  assert.deepEqual(
    rows[1]!.destinations.map((item) => item.target),
    ["page:bound", "page:explicit"],
  );
  assert.deepEqual(
    rows[2]!.destinations.map((item) => item.target),
    ["page:default"],
  );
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
    connection.path.startsWith(
      `M ${landing.x + PAGE_FLOW_WIDTH - 1} ` + (landing.y + action.y) + " ",
    ),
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
        edge.source === landing.page.identity &&
        edge.path.startsWith(`M ${position.x + PAGE_FLOW_WIDTH - 1} `),
    ),
  );
});

test("projects overlay opens separately from navigation and local state actions", () => {
  const overlay = page("modal", "Create post");
  const flow = projectPageFlow(
    [
      page("home", "Home", [
        {
          id: "create",
          type: "button",
          props: { label: "Create post" },
          action: {
            type: "sequence",
            actions: [
              { type: "open", target: { kind: "page", id: "modal" } },
              { type: "toggle", state: "selected" },
            ],
          },
        },
      ]),
      { ...overlay, value: { ...overlay.value, presentation: "overlay" } },
    ],
    "page:home",
    {},
  );
  assert.equal(flow.edges.length, 1);
  assert.equal(flow.edges[0]?.kind, "open");
  assert.equal(flow.edges[0]?.target, "page:modal");
});

test("collapsed sections retain descendant wires and expanded rows expose their depth", () => {
  const resources = [
    page("home", "Home", [
      {
        id: "header",
        type: "section",
        props: { text: "Header" },
        children: [
          {
            id: "search",
            type: "button",
            props: { label: "Search" },
            action: navigate("search"),
          },
        ],
      },
    ]),
    page("search", "Search"),
  ];
  const collapsed = projectPageFlow(resources, "page:home", {}, {});
  assert.deepEqual(
    collapsed.nodes[0]?.rows.map((row) => row.id),
    ["header"],
  );
  assert.equal(collapsed.edges[0]?.target, "page:search");
  const expanded = projectPageFlow(
    resources,
    "page:home",
    {},
    { [JSON.stringify(["page:home", "header"])]: true },
  );
  assert.deepEqual(
    expanded.nodes[0]?.rows.map((row) => [row.id, row.depth]),
    [
      ["header", 0],
      ["search", 1],
    ],
  );
  assert.equal(expanded.edges[0]?.target, "page:search");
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
