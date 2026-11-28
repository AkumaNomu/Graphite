import type { BlueprintResource } from "../ipc/vault.ts";
import {
  compositionField,
  isBlueprintCompositionTree,
} from "./compositionCore.ts";

export type PageNodeDisplayMode = "compact" | "structural" | "schematic";

export interface BoardLayerVisibility {
  readonly navigation: boolean;
  readonly components: boolean;
  readonly assets: boolean;
  readonly conditions: boolean;
}

export interface PageStateSpec {
  readonly id?: string;
  readonly name: string;
  readonly condition?: string;
  readonly summary?: string;
  readonly affectedRowIds?: readonly string[];
}

export interface PageLayoutHints {
  readonly arrangement?: string;
  readonly position?: string;
  readonly responsive?: string;
  readonly repetition?: string;
  readonly visibility?: string;
  readonly description?: string;
}

export interface DerivedPageLink {
  readonly identity: string;
  readonly name: string;
  readonly kind: "navigate" | "open";
  readonly conditional: boolean;
  readonly viaComponent?: string;
  readonly sourceLabel: string;
}

export interface PageSchematicBlock {
  readonly id: string;
  readonly label: string;
  readonly role: "bar" | "side" | "split" | "block";
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
  readonly columns?: readonly string[];
}

function asRecord(value: unknown): Record<string, unknown> {
  return value && typeof value === "object" && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : {};
}

export function pageDataRequirements(
  pageValue: Readonly<Record<string, unknown>>,
): string[] {
  const raw = Array.isArray(pageValue.requires)
    ? pageValue.requires
    : Array.isArray(pageValue.dataRequirements)
      ? pageValue.dataRequirements
      : [];
  return raw
    .map((item) => {
      if (typeof item === "string") return item.trim();
      const rec = asRecord(item);
      const name = String(rec.path ?? rec.name ?? rec.id ?? "").trim();
      const desc = String(rec.description ?? "").trim();
      return name ? (desc ? `${name} — ${desc}` : name) : "";
    })
    .filter(Boolean);
}

export function pageFunctionalRequirements(
  pageValue: Readonly<Record<string, unknown>>,
): string[] {
  const raw = Array.isArray(pageValue.requirements)
    ? pageValue.requirements
    : [];
  return raw
    .map((item) => {
      if (typeof item === "string") return item.trim();
      const rec = asRecord(item);
      return String(
        rec.text ?? rec.description ?? rec.title ?? rec.name ?? "",
      ).trim();
    })
    .filter(Boolean);
}

export function pageStateSpecs(
  pageValue: Readonly<Record<string, unknown>>,
): PageStateSpec[] {
  const raw = Array.isArray(pageValue.states) ? pageValue.states : [];
  return raw.flatMap((item): PageStateSpec[] => {
    if (typeof item === "string" && item.trim()) {
      return [{ name: item.trim() }];
    }
    const rec = asRecord(item);
    const name = String(rec.name ?? rec.label ?? rec.id ?? "").trim();
    if (!name) return [];
    const condition =
      typeof rec.condition === "string" && rec.condition.trim()
        ? rec.condition.trim()
        : undefined;
    const summary =
      typeof rec.summary === "string" && rec.summary.trim()
        ? rec.summary.trim()
        : typeof rec.description === "string" && rec.description.trim()
          ? rec.description.trim()
          : undefined;
    const rawAffected = Array.isArray(rec.affectedRowIds)
      ? rec.affectedRowIds
      : Array.isArray(rec.affectedRows)
        ? rec.affectedRows
        : [];
    const affectedRowIds = rawAffected
      .filter(
        (id): id is string => typeof id === "string" && id.trim().length > 0,
      )
      .map((id) => id.trim());
    return [
      {
        ...(typeof rec.id === "string" && rec.id.trim()
          ? { id: rec.id.trim() }
          : {}),
        name,
        ...(condition ? { condition } : {}),
        ...(summary ? { summary } : {}),
        ...(affectedRowIds.length > 0 ? { affectedRowIds } : {}),
      },
    ];
  });
}

export function pageLayoutHints(
  element: Readonly<Record<string, unknown>>,
): PageLayoutHints {
  const hints = asRecord(element.layoutHints ?? element.layout);
  const pick = (key: string): string | undefined => {
    const value = hints[key] ?? element[key];
    return typeof value === "string" && value.trim() ? value.trim() : undefined;
  };
  const arrangement = pick("arrangement");
  const position = pick("position");
  const responsive = pick("responsive");
  const repetition = pick("repetition");
  const visibility = pick("visibility");
  const description =
    typeof hints.description === "string" && hints.description.trim()
      ? hints.description.trim()
      : undefined;
  return {
    ...(arrangement ? { arrangement } : {}),
    ...(position ? { position } : {}),
    ...(responsive ? { responsive } : {}),
    ...(repetition ? { repetition } : {}),
    ...(visibility ? { visibility } : {}),
    ...(description ? { description } : {}),
  };
}

function collectActionTargets(
  action: unknown,
  conditional = false,
): { target: string; kind: "navigate" | "open"; conditional: boolean }[] {
  if (Array.isArray(action)) {
    return action.flatMap((item) => collectActionTargets(item, conditional));
  }
  if (!action || typeof action !== "object") return [];
  const rec = asRecord(action);
  const target = asRecord(rec.target);
  if (
    (rec.type === "navigate" || rec.type === "open") &&
    target.kind === "page" &&
    typeof target.id === "string" &&
    target.id.trim()
  ) {
    return [{ target: `page:${target.id}`, kind: rec.type, conditional }];
  }
  return [
    ...collectActionTargets(rec.onSuccess, true),
    ...collectActionTargets(rec.onError, true),
    ...collectActionTargets(rec.then, true),
    ...collectActionTargets(rec.else, true),
    ...collectActionTargets(rec.actions, conditional),
    ...collectActionTargets(rec.steps, conditional),
  ];
}

function elementLabel(
  element: Record<string, unknown>,
  names: ReadonlyMap<string, string>,
): string {
  const props = asRecord(element.props);
  const comp = asRecord(element.component);
  const candidate = [
    element.name,
    props.label,
    props.text,
    props.title,
    typeof comp.id === "string" ? names.get(`component:${comp.id}`) : undefined,
    element.id,
  ].find((item): item is string => typeof item === "string" && !!item.trim());
  return candidate ?? "Element";
}

function collectComponentNavTargets(
  component: BlueprintResource,
  components: ReadonlyMap<string, BlueprintResource>,
  names: ReadonlyMap<string, string>,
  visited = new Set<string>(),
): {
  target: string;
  kind: "navigate" | "open";
  conditional: boolean;
  viaComponent: string;
  sourceLabel: string;
}[] {
  if (visited.has(component.identity) || visited.size >= 32) return [];
  const nextVisited = new Set(visited).add(component.identity);
  const results: {
    target: string;
    kind: "navigate" | "open";
    conditional: boolean;
    viaComponent: string;
    sourceLabel: string;
  }[] = [];

  if (Array.isArray(component.value.interactions)) {
    for (const item of component.value.interactions) {
      const rule = asRecord(item);
      for (const hit of collectActionTargets(rule.action)) {
        results.push({
          ...hit,
          viaComponent: component.name,
          sourceLabel:
            typeof rule.source === "string" && rule.source.trim()
              ? rule.source
              : component.name,
        });
      }
    }
  }

  const walkTree = (items: unknown, depth = 0): void => {
    if (!Array.isArray(items) || depth > 64) return;
    for (const raw of items) {
      const el = asRecord(raw);
      const label = elementLabel(el, names);
      for (const hit of collectActionTargets(el.action)) {
        results.push({
          ...hit,
          viaComponent: component.name,
          sourceLabel: label,
        });
      }
      const compRef = asRecord(el.component);
      if (compRef.kind === "component" && typeof compRef.id === "string") {
        const nested = components.get(`component:${compRef.id}`);
        if (nested) {
          for (const hit of collectComponentNavTargets(
            nested,
            components,
            names,
            nextVisited,
          )) {
            results.push(hit);
          }
        }
      }
      walkTree(el.children, depth + 1);
      if (el.itemTemplate && typeof el.itemTemplate === "object") {
        walkTree([el.itemTemplate], depth + 1);
      }
    }
  };

  const base = component.value[compositionField("component", component.value)];
  if (isBlueprintCompositionTree(base)) {
    walkTree(base);
  }
  return results;
}

function collectPageOutgoing(
  page: BlueprintResource,
  pagesById: ReadonlyMap<string, BlueprintResource>,
  components: ReadonlyMap<string, BlueprintResource>,
  names: ReadonlyMap<string, string>,
): DerivedPageLink[] {
  const byKey = new Map<string, DerivedPageLink>();
  const addLink = (
    targetId: string,
    kind: "navigate" | "open",
    conditional: boolean,
    sourceLabel: string,
    viaComponent?: string,
  ) => {
    const target = pagesById.get(targetId);
    if (!target || target.identity === page.identity) return;
    const key = `${target.identity}:${kind}:${viaComponent ?? ""}`;
    const prev = byKey.get(key);
    if (!prev || (prev.conditional && !conditional)) {
      byKey.set(key, {
        identity: target.identity,
        name: target.name,
        kind,
        conditional,
        sourceLabel,
        ...(viaComponent ? { viaComponent } : {}),
      });
    }
  };

  if (Array.isArray(page.value.interactions)) {
    for (const raw of page.value.interactions) {
      const rule = asRecord(raw);
      const label =
        typeof rule.source === "string" && rule.source.trim()
          ? rule.source
          : "Page interaction";
      for (const hit of collectActionTargets(rule.action)) {
        addLink(hit.target, hit.kind, hit.conditional, label);
      }
    }
  }

  const walkElements = (items: unknown, depth = 0): void => {
    if (!Array.isArray(items) || depth > 64) return;
    for (const raw of items) {
      const el = asRecord(raw);
      const label = elementLabel(el, names);
      for (const hit of collectActionTargets(el.action)) {
        addLink(hit.target, hit.kind, hit.conditional, label);
      }
      const compRef = asRecord(el.component);
      if (compRef.kind === "component" && typeof compRef.id === "string") {
        const def = components.get(`component:${compRef.id}`);
        if (def) {
          for (const hit of collectComponentNavTargets(
            def,
            components,
            names,
          )) {
            addLink(
              hit.target,
              hit.kind,
              hit.conditional,
              hit.sourceLabel,
              hit.viaComponent,
            );
          }
        }
      }
      walkElements(el.children, depth + 1);
      if (el.itemTemplate && typeof el.itemTemplate === "object") {
        walkElements([el.itemTemplate], depth + 1);
      }
    }
  };
  walkElements(page.value.children);
  if (Array.isArray(page.value.redirects)) {
    for (const raw of page.value.redirects) {
      const redir = asRecord(raw);
      const target = asRecord(redir.target);
      if (
        target.kind === "page" &&
        typeof target.id === "string" &&
        target.id.trim()
      ) {
        const cond =
          typeof redir.condition === "string" && redir.condition.trim()
            ? redir.condition.trim()
            : "";
        addLink(
          `page:${target.id.trim()}`,
          "navigate",
          Boolean(cond),
          cond ? `Redirect (${cond})` : "Redirect",
        );
      }
    }
  }
  return [...byKey.values()];
}

export function derivePageNavigation(
  pageIdentity: string,
  resources: readonly BlueprintResource[],
): {
  readonly incoming: readonly DerivedPageLink[];
  readonly outgoing: readonly DerivedPageLink[];
} {
  const pages = resources.filter((r) => r.kind === "page");
  const pagesById = new Map(pages.map((p) => [p.identity, p]));
  const components = new Map(
    resources.filter((r) => r.kind === "component").map((c) => [c.identity, c]),
  );
  const names = new Map(resources.map((r) => [r.identity, r.name]));

  const currentPage = pagesById.get(pageIdentity);
  if (!currentPage) return { incoming: [], outgoing: [] };

  const outgoing = collectPageOutgoing(
    currentPage,
    pagesById,
    components,
    names,
  );
  const incoming: DerivedPageLink[] = [];
  for (const other of pages) {
    if (other.identity === pageIdentity) continue;
    const links = collectPageOutgoing(other, pagesById, components, names);
    for (const link of links) {
      if (link.identity === pageIdentity) {
        incoming.push({
          identity: other.identity,
          name: other.name,
          kind: link.kind,
          conditional: link.conditional,
          sourceLabel: link.sourceLabel,
          ...(link.viaComponent ? { viaComponent: link.viaComponent } : {}),
        });
      }
    }
  }
  return { incoming, outgoing };
}

export function derivePageSchematicBlocks(
  page: BlueprintResource,
  components: ReadonlyMap<string, BlueprintResource>,
  cardWidth = 288,
): { readonly blocks: readonly PageSchematicBlock[]; readonly height: number } {
  const children = Array.isArray(page.value.children)
    ? page.value.children.map(asRecord)
    : [];
  const names = new Map(
    [...components.values()].map((c) => [c.identity, c.name]),
  );
  const innerWidth = cardWidth - 28;
  const blocks: PageSchematicBlock[] = [];
  let y = 72;

  for (const [index, el] of children.slice(0, 6).entries()) {
    const id = typeof el.id === "string" ? el.id : `block-${index}`;
    const type = String(el.type ?? "");
    const hints = pageLayoutHints(el);
    const label = elementLabel(el, names).slice(0, 22);
    const isHeaderOrFooter =
      ["header", "navigation", "bottomNavigation", "footer"].includes(type) ||
      hints.position === "header" ||
      hints.position === "footer" ||
      /nav|header|footer/i.test(label);
    const isSidebar = hints.position === "sidebar" || /sidebar/i.test(label);
    const nested = Array.isArray(el.children) ? el.children.map(asRecord) : [];
    const isSplit =
      (type === "row" ||
        type === "grid" ||
        type === "split" ||
        hints.arrangement === "horizontal" ||
        hints.arrangement === "grid") &&
      nested.length >= 2;

    if (isHeaderOrFooter) {
      blocks.push({
        id,
        label,
        role: "bar",
        x: 14,
        y,
        width: innerWidth,
        height: 22,
      });
      y += 28;
    } else if (isSplit) {
      const cols = nested
        .slice(0, 2)
        .map((c) => elementLabel(c, names).slice(0, 12));
      blocks.push({
        id,
        label,
        role: "split",
        x: 14,
        y,
        width: innerWidth,
        height: 36,
        columns: cols,
      });
      y += 42;
    } else if (isSidebar) {
      blocks.push({
        id,
        label,
        role: "side",
        x: 14,
        y,
        width: Math.round(innerWidth * 0.42),
        height: 30,
      });
      y += 36;
    } else {
      blocks.push({
        id,
        label,
        role: "block",
        x: 14,
        y,
        width: innerWidth,
        height: 28,
      });
      y += 34;
    }
  }

  if (blocks.length === 0) {
    blocks.push({
      id: "empty-schematic",
      label: "Empty composition",
      role: "block",
      x: 14,
      y,
      width: innerWidth,
      height: 28,
    });
    y += 34;
  }

  return { blocks, height: y + 14 };
}

export function diagnosticSeverity(code: string): "error" | "advisory" {
  switch (code) {
    case "UNREACHABLE_PAGE":
    case "UNUSED_RESOURCE":
    case "MISSING_STATES":
    case "MISSING_ERROR_STATE":
    case "UNREACHABLE_FLOW_STEP":
    case "UNTERMINATED_FLOW_BRANCH":
    case "FLOW_CYCLE_WITHOUT_OUTCOME":
    case "UNSPECIFIED_WRITE_FAILURE":
      return "advisory";
    default:
      return "error";
  }
}

export function formatPageSpecificationExport(
  page: BlueprintResource,
  resources: readonly BlueprintResource[],
): string {
  const lines: string[] = [];
  const route =
    page.value.presentation === "overlay"
      ? "Overlay (no route)"
      : String(page.value.route ?? "(none)");
  const access = String(page.value.access ?? "public");
  const purpose = String(page.value.purpose ?? "").trim();

  lines.push(`# Page: ${page.name}`);
  lines.push(`identity: ${page.identity}`);
  lines.push(`route: ${route}`);
  lines.push(`access: ${access}`);
  if (purpose) lines.push(`purpose: ${purpose}`);

  const requires = pageDataRequirements(page.value);
  if (requires.length) {
    lines.push("", "requires:");
    for (const item of requires) lines.push(`  - ${item}`);
  }

  const states = pageStateSpecs(page.value);
  if (states.length) {
    lines.push("", "states:");
    for (const s of states) {
      const details = [s.condition, s.summary].filter(Boolean).join(" — ");
      lines.push(`  - ${s.name}${details ? `: ${details}` : ""}`);
    }
  }

  const nav = derivePageNavigation(page.identity, resources);
  if (nav.incoming.length || nav.outgoing.length) {
    lines.push("", "navigation:");
    for (const link of nav.incoming) {
      lines.push(
        `  - incoming: ${link.name} (${link.identity})${link.viaComponent ? ` [via ${link.viaComponent}]` : ""}`,
      );
    }
    for (const link of nav.outgoing) {
      lines.push(
        `  - outgoing: ${link.name} (${link.identity})${link.viaComponent ? ` [via ${link.viaComponent}]` : ""}`,
      );
    }
  }

  const reqs = pageFunctionalRequirements(page.value);
  if (reqs.length) {
    lines.push("", "requirements:");
    for (const r of reqs) lines.push(`  - ${r}`);
  }

  return lines.join("\n");
}
