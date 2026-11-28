import type { BlueprintResource } from "../ipc/vault.ts";
import type { ResourceDiagnostic, ResourceReference } from "./contract.ts";
import { compositionComponentIdentity } from "./compositionCore.ts";

export interface RoutePathParamSpec {
  readonly name: string;
  readonly description?: string;
  readonly [key: string]: unknown;
}

export interface RouteQueryParamSpec {
  readonly name: string;
  readonly description?: string;
  readonly allowedValues?: readonly string[];
  readonly default?: string;
  readonly [key: string]: unknown;
}

export interface PageRedirectSpec {
  readonly id?: string;
  readonly condition?: string;
  readonly target: ResourceReference;
  readonly paramMappings?: Readonly<Record<string, string>>;
  readonly [key: string]: unknown;
}

export type FlowOutcomeKind = "success" | "failure" | "cancelled";

export interface FlowStepSpec {
  readonly id: string;
  readonly label: string;
  readonly page?: ResourceReference;
  readonly rowId?: string;
  readonly endpoint?: ResourceReference;
  readonly outcome?: FlowOutcomeKind;
  readonly data?: readonly ResourceReference[];
  readonly [key: string]: unknown;
}

export interface FlowTransitionSpec {
  readonly id?: string;
  readonly from: string;
  readonly to: string;
  readonly label?: string;
  readonly condition?: string;
  readonly [key: string]: unknown;
}

export interface FlowSpec {
  readonly entryStepId?: string;
  readonly steps: readonly FlowStepSpec[];
  readonly transitions: readonly FlowTransitionSpec[];
}

export interface DataDependencyLink {
  readonly targetIdentity: string;
  readonly kind: string;
  readonly id: string;
  readonly role: "reads" | "writes";
  readonly actorIdentity: string;
  readonly actorName: string;
  readonly actorKind: string;
  readonly stepId?: string;
  readonly stepLabel?: string;
  readonly indirect: boolean;
}

export interface VariantUseSite {
  readonly resourceIdentity: string;
  readonly resourceName: string;
  readonly resourceKind: string;
  readonly rowId: string;
  readonly rowLabel: string;
  readonly visibilityCondition?: string;
}

function asRecord(value: unknown): Record<string, unknown> {
  return value && typeof value === "object" && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : {};
}

function asTrimmedString(value: unknown): string | undefined {
  return typeof value === "string" && value.trim() ? value.trim() : undefined;
}

export function isTypedRef(value: unknown): value is ResourceReference {
  const rec = asRecord(value);
  return (
    typeof rec.kind === "string" &&
    rec.kind.trim().length > 0 &&
    typeof rec.id === "string" &&
    rec.id.trim().length > 0
  );
}

/** Extract path parameter names from Next.js `[id]`, `[...slug]`, `:id`, or `{id}` patterns. */
export function extractRoutePlaceholders(pattern: string): string[] {
  const names: string[] = [];
  const seen = new Set<string>();
  for (const segment of pattern.split("/")) {
    const trimmed = segment.trim();
    if (!trimmed) continue;
    let name = "";
    const optionalCatchAll = /^\[\[\.\.\.([A-Za-z0-9_.-]+)\]\]$/.exec(trimmed);
    const catchAll = /^\[\.\.\.([A-Za-z0-9_.-]+)\]$/.exec(trimmed);
    const bracket = /^\[([A-Za-z0-9_.-]+)\]$/.exec(trimmed);
    const colon = /^:([A-Za-z0-9_.-]+)$/.exec(trimmed);
    const brace = /^\{([A-Za-z0-9_.-]+)\}$/.exec(trimmed);
    if (optionalCatchAll) name = optionalCatchAll[1] ?? "";
    else if (catchAll) name = catchAll[1] ?? "";
    else if (bracket) name = bracket[1] ?? "";
    else if (colon) name = colon[1] ?? "";
    else if (brace) name = brace[1] ?? "";
    if (name && !seen.has(name)) {
      seen.add(name);
      names.push(name);
    }
  }
  return names;
}

export function pagePathParams(
  pageValue: Readonly<Record<string, unknown>>,
): RoutePathParamSpec[] {
  const raw = Array.isArray(pageValue.pathParams) ? pageValue.pathParams : [];
  return raw.flatMap((item): RoutePathParamSpec[] => {
    if (typeof item === "string" && item.trim()) {
      return [{ name: item.trim() }];
    }
    const rec = asRecord(item);
    const name = asTrimmedString(rec.name);
    if (!name) return [];
    const description = asTrimmedString(rec.description);
    return [
      {
        ...rec,
        name,
        ...(description ? { description } : {}),
      },
    ];
  });
}

export function pageQueryParams(
  pageValue: Readonly<Record<string, unknown>>,
): RouteQueryParamSpec[] {
  const raw = Array.isArray(pageValue.queryParams) ? pageValue.queryParams : [];
  return raw.flatMap((item): RouteQueryParamSpec[] => {
    if (typeof item === "string" && item.trim()) {
      return [{ name: item.trim() }];
    }
    const rec = asRecord(item);
    const name = asTrimmedString(rec.name);
    if (!name) return [];
    const description = asTrimmedString(rec.description);
    const allowedValues = Array.isArray(rec.allowedValues)
      ? rec.allowedValues
          .filter(
            (v): v is string => typeof v === "string" && v.trim().length > 0,
          )
          .map((v) => v.trim())
      : undefined;
    const defaultVal = asTrimmedString(rec.default);
    return [
      {
        ...rec,
        name,
        ...(description ? { description } : {}),
        ...(allowedValues && allowedValues.length > 0 ? { allowedValues } : {}),
        ...(defaultVal !== undefined ? { default: defaultVal } : {}),
      },
    ];
  });
}

export function pageRedirects(
  pageValue: Readonly<Record<string, unknown>>,
): PageRedirectSpec[] {
  const raw = Array.isArray(pageValue.redirects) ? pageValue.redirects : [];
  return raw.flatMap((item): PageRedirectSpec[] => {
    const rec = asRecord(item);
    if (!isTypedRef(rec.target)) return [];
    const id = asTrimmedString(rec.id);
    const condition = asTrimmedString(rec.condition);
    const paramMappings =
      rec.paramMappings &&
      typeof rec.paramMappings === "object" &&
      !Array.isArray(rec.paramMappings)
        ? Object.fromEntries(
            Object.entries(rec.paramMappings as Record<string, unknown>).filter(
              (entry): entry is [string, string] =>
                typeof entry[1] === "string",
            ),
          )
        : undefined;
    return [
      {
        ...rec,
        ...(id ? { id } : {}),
        ...(condition ? { condition } : {}),
        target: rec.target,
        ...(paramMappings && Object.keys(paramMappings).length > 0
          ? { paramMappings }
          : {}),
      },
    ];
  });
}

export function flowSpec(
  flowValue: Readonly<Record<string, unknown>>,
): FlowSpec {
  const entryStepId =
    asTrimmedString(flowValue.entryStepId) ?? asTrimmedString(flowValue.entry);
  const rawSteps = Array.isArray(flowValue.steps) ? flowValue.steps : [];
  const steps: FlowStepSpec[] = rawSteps.flatMap((item): FlowStepSpec[] => {
    const rec = asRecord(item);
    const id = asTrimmedString(rec.id);
    if (!id) return [];
    const label = asTrimmedString(rec.label) ?? asTrimmedString(rec.name) ?? id;
    const page = isTypedRef(rec.page) ? rec.page : undefined;
    const rowId = asTrimmedString(rec.rowId);
    const endpoint = isTypedRef(rec.endpoint) ? rec.endpoint : undefined;
    const rawOutcome = asTrimmedString(rec.outcome);
    const outcome: FlowOutcomeKind | undefined =
      rawOutcome === "success" ||
      rawOutcome === "failure" ||
      rawOutcome === "cancelled"
        ? rawOutcome
        : undefined;
    const data = Array.isArray(rec.data)
      ? rec.data.filter(isTypedRef)
      : undefined;
    return [
      {
        ...rec,
        id,
        label,
        ...(page ? { page } : {}),
        ...(rowId ? { rowId } : {}),
        ...(endpoint ? { endpoint } : {}),
        ...(outcome ? { outcome } : {}),
        ...(data && data.length > 0 ? { data } : {}),
      },
    ];
  });

  const rawTransitions = Array.isArray(flowValue.transitions)
    ? flowValue.transitions
    : [];
  const transitions: FlowTransitionSpec[] = rawTransitions.flatMap(
    (item): FlowTransitionSpec[] => {
      const rec = asRecord(item);
      const from = asTrimmedString(rec.from) ?? asTrimmedString(rec.source);
      const to = asTrimmedString(rec.to) ?? asTrimmedString(rec.target);
      if (!from || !to) return [];
      const id = asTrimmedString(rec.id);
      const label = asTrimmedString(rec.label);
      const condition = asTrimmedString(rec.condition);
      return [
        {
          ...rec,
          ...(id ? { id } : {}),
          from,
          to,
          ...(label ? { label } : {}),
          ...(condition ? { condition } : {}),
        },
      ];
    },
  );

  return {
    ...(entryStepId ? { entryStepId } : {}),
    steps,
    transitions,
  };
}

export function slugifyLocalId(label: string, fallback = "item"): string {
  return (
    label
      .toLowerCase()
      .trim()
      .replace(/[^a-z0-9._-]+/g, "-")
      .replace(/^-+|-+$/g, "")
      .slice(0, 64) || fallback
  );
}

export function uniqueLocalId(
  label: string,
  existing: ReadonlySet<string>,
  fallback = "item",
): string {
  const stem = slugifyLocalId(label, fallback);
  let candidate = stem;
  for (let i = 2; existing.has(candidate); i += 1) {
    candidate = `${stem}-${i}`;
  }
  return candidate;
}

export function collectCompositionRowIds(
  items: unknown,
  out: Set<string> = new Set(),
  depth = 0,
): Set<string> {
  if (!Array.isArray(items) || depth > 64) return out;
  for (const raw of items) {
    const el = asRecord(raw);
    if (typeof el.id === "string" && el.id.trim()) {
      out.add(el.id.trim());
    }
    if (Array.isArray(el.children)) {
      collectCompositionRowIds(el.children, out, depth + 1);
    }
    if (el.itemTemplate && typeof el.itemTemplate === "object") {
      collectCompositionRowIds([el.itemTemplate], out, depth + 1);
    }
  }
  return out;
}

export function listCompositionRowSummaries(
  items: unknown,
  names: ReadonlyMap<string, string>,
  depth = 0,
  out: { id: string; label: string; depth: number }[] = [],
): { id: string; label: string; depth: number }[] {
  if (!Array.isArray(items) || depth > 64) return out;
  for (const raw of items) {
    const el = asRecord(raw);
    const id = asTrimmedString(el.id);
    if (id) {
      const props = asRecord(el.props);
      const comp = asRecord(el.component);
      const label =
        asTrimmedString(el.name) ??
        asTrimmedString(props.label) ??
        asTrimmedString(props.text) ??
        asTrimmedString(props.title) ??
        (typeof comp.id === "string"
          ? names.get(`component:${comp.id}`)
          : undefined) ??
        id;
      out.push({ id, label, depth });
    }
    if (Array.isArray(el.children)) {
      listCompositionRowSummaries(el.children, names, depth + 1, out);
    }
    if (el.itemTemplate && typeof el.itemTemplate === "object") {
      listCompositionRowSummaries([el.itemTemplate], names, depth + 1, out);
    }
  }
  return out;
}

function extractDirectDataRefs(
  value: Readonly<Record<string, unknown>>,
): { kind: string; id: string; role: "reads" | "writes" }[] {
  const result: { kind: string; id: string; role: "reads" | "writes" }[] = [];
  const seen = new Set<string>();
  const add = (ref: unknown) => {
    if (!isTypedRef(ref)) return;
    if (ref.kind !== "data" && ref.kind !== "model") return;
    const role =
      ref.role === "writes" ? "writes" : ref.role === "reads" ? "reads" : null;
    if (!role) return;
    const key = `${ref.kind}:${ref.id}:${role}`;
    if (seen.has(key)) return;
    seen.add(key);
    result.push({ kind: ref.kind, id: ref.id, role });
  };
  if (Array.isArray(value.data)) value.data.forEach(add);
  if (Array.isArray(value.references)) value.references.forEach(add);
  return result;
}

export function resourceDataDependencies(
  resource: BlueprintResource,
  allResources: readonly BlueprintResource[],
): DataDependencyLink[] {
  const links: DataDependencyLink[] = [];
  const seen = new Set<string>();
  const push = (link: DataDependencyLink) => {
    const key = `${link.targetIdentity}:${link.role}:${link.actorIdentity}:${link.stepId ?? ""}:${link.indirect}`;
    if (seen.has(key)) return;
    seen.add(key);
    links.push(link);
  };

  for (const ref of extractDirectDataRefs(resource.value)) {
    push({
      targetIdentity: `${ref.kind}:${ref.id}`,
      kind: ref.kind,
      id: ref.id,
      role: ref.role,
      actorIdentity: resource.identity,
      actorName: resource.name,
      actorKind: resource.kind,
      indirect: false,
    });
  }

  if (resource.kind === "flow") {
    const flow = flowSpec(resource.value);
    for (const step of flow.steps) {
      for (const ref of step.data ?? []) {
        if (
          (ref.kind === "data" || ref.kind === "model") &&
          (ref.role === "reads" || ref.role === "writes")
        ) {
          push({
            targetIdentity: `${ref.kind}:${ref.id}`,
            kind: ref.kind,
            id: ref.id,
            role: ref.role,
            actorIdentity: resource.identity,
            actorName: resource.name,
            actorKind: resource.kind,
            stepId: step.id,
            stepLabel: step.label,
            indirect: false,
          });
        }
      }
    }
  }

  if (resource.kind === "page") {
    const endpointById = new Map(
      allResources
        .filter((r) => r.kind === "endpoint")
        .map((r) => [r.identity, r]),
    );
    for (const candidate of allResources) {
      if (candidate.kind !== "flow") continue;
      const flow = flowSpec(candidate.value);
      const touchesPage = flow.steps.some(
        (step) => step.page?.kind === "page" && step.page.id === resource.id,
      );
      if (!touchesPage) continue;
      for (const step of flow.steps) {
        const stepMatchesPage =
          step.page?.kind === "page" && step.page.id === resource.id;
        for (const ref of step.data ?? []) {
          if (
            (ref.kind === "data" || ref.kind === "model") &&
            (ref.role === "reads" || ref.role === "writes")
          ) {
            push({
              targetIdentity: `${ref.kind}:${ref.id}`,
              kind: ref.kind,
              id: ref.id,
              role: ref.role,
              actorIdentity: candidate.identity,
              actorName: candidate.name,
              actorKind: candidate.kind,
              stepId: step.id,
              stepLabel: step.label,
              indirect: true,
            });
          }
        }
        if (
          step.endpoint &&
          (stepMatchesPage || step.endpoint.kind === "endpoint")
        ) {
          const ep = endpointById.get(
            `${step.endpoint.kind}:${step.endpoint.id}`,
          );
          if (ep) {
            for (const ref of extractDirectDataRefs(ep.value)) {
              push({
                targetIdentity: `${ref.kind}:${ref.id}`,
                kind: ref.kind,
                id: ref.id,
                role: ref.role,
                actorIdentity: ep.identity,
                actorName: ep.name,
                actorKind: ep.kind,
                stepId: step.id,
                stepLabel: step.label,
                indirect: true,
              });
            }
          }
        }
      }
    }
  }

  return links;
}

export function dataUseSites(
  dataIdentity: string,
  allResources: readonly BlueprintResource[],
): DataDependencyLink[] {
  const results: DataDependencyLink[] = [];
  for (const resource of allResources) {
    if (resource.kind === "data" || resource.kind === "model") continue;
    for (const link of resourceDataDependencies(resource, allResources)) {
      if (!link.indirect && link.targetIdentity === dataIdentity) {
        results.push(link);
      }
    }
  }
  return results;
}

export function flowsForPage(
  pageId: string,
  allResources: readonly BlueprintResource[],
): BlueprintResource[] {
  return allResources.filter((resource) => {
    if (resource.kind !== "flow") return false;
    const flow = flowSpec(resource.value);
    return flow.steps.some(
      (step) => step.page?.kind === "page" && step.page.id === pageId,
    );
  });
}

export function componentVariantUseSites(
  componentId: string,
  variantId: string | undefined,
  allResources: readonly BlueprintResource[],
): VariantUseSite[] {
  const sites: VariantUseSite[] = [];
  const walk = (items: unknown, owner: BlueprintResource, depth = 0): void => {
    if (!Array.isArray(items) || depth > 64) return;
    for (const raw of items) {
      const el = asRecord(raw);
      if (
        compositionComponentIdentity(el) === `component:${componentId}` &&
        (variantId === undefined || el.variantId === variantId)
      ) {
        const rowId = asTrimmedString(el.id) ?? "instance";
        const props = asRecord(el.props);
        const rowLabel =
          asTrimmedString(el.name) ?? asTrimmedString(props.label) ?? rowId;
        const visibilityCondition = asTrimmedString(el.visibilityCondition);
        sites.push({
          resourceIdentity: owner.identity,
          resourceName: owner.name,
          resourceKind: owner.kind,
          rowId,
          rowLabel,
          ...(visibilityCondition ? { visibilityCondition } : {}),
        });
      }
      if (Array.isArray(el.children)) walk(el.children, owner, depth + 1);
      if (el.itemTemplate && typeof el.itemTemplate === "object") {
        walk([el.itemTemplate], owner, depth + 1);
      }
    }
  };
  for (const resource of allResources) {
    if (resource.kind !== "page" && resource.kind !== "component") continue;
    walk(resource.value.children ?? resource.value.composition, resource);
  }
  return sites;
}

/** Pure diagnostic derivation for routes, params, flows, page states, and data coverage. */
export function deriveBehaviorDiagnostics(
  resources: readonly BlueprintResource[],
): ResourceDiagnostic[] {
  const diagnostics: ResourceDiagnostic[] = [];
  const byIdentity = new Map(resources.map((r) => [r.identity, r]));

  for (const resource of resources) {
    if (resource.kind === "page") {
      const route = asTrimmedString(resource.value.route) ?? "";
      const placeholders = extractRoutePlaceholders(route);
      const pathParams = pagePathParams(resource.value);
      const declaredNames = new Set<string>();
      for (const param of pathParams) {
        if (declaredNames.has(param.name)) {
          diagnostics.push({
            code: "DUPLICATE_PATH_PARAM",
            message: `Path parameter '${param.name}' is declared more than once on '${resource.name}'.`,
            relativePath: resource.relativePath,
            resourceIdentity: resource.identity,
          });
        }
        declaredNames.add(param.name);
        if (!placeholders.includes(param.name)) {
          diagnostics.push({
            code: "UNUSED_PATH_PARAM",
            message: `Declared path parameter '${param.name}' is absent from route '${route || "(none)"}'.`,
            relativePath: resource.relativePath,
            resourceIdentity: resource.identity,
          });
        }
      }
      const hasStructuredParams =
        resource.value.pathParams !== undefined ||
        /\[[^\]]+\]|\{[^}]+\}/.test(route);
      if (hasStructuredParams) {
        for (const placeholder of placeholders) {
          if (!declaredNames.has(placeholder)) {
            diagnostics.push({
              code: "UNDECLARED_ROUTE_PARAM",
              message: `Route placeholder '${placeholder}' in '${route}' lacks a pathParams declaration.`,
              relativePath: resource.relativePath,
              resourceIdentity: resource.identity,
            });
          }
        }
      }

      for (const qp of pageQueryParams(resource.value)) {
        if (
          qp.default !== undefined &&
          qp.allowedValues &&
          qp.allowedValues.length > 0 &&
          !qp.allowedValues.includes(qp.default)
        ) {
          diagnostics.push({
            code: "INVALID_QUERY_DEFAULT",
            message: `Query parameter '${qp.name}' default '${qp.default}' is outside allowedValues.`,
            relativePath: resource.relativePath,
            resourceIdentity: resource.identity,
          });
        }
      }

      for (const redir of pageRedirects(resource.value)) {
        const targetId = `${redir.target.kind}:${redir.target.id}`;
        const target = byIdentity.get(targetId);
        if (
          redir.target.kind !== "page" ||
          (target && target.kind !== "page")
        ) {
          diagnostics.push({
            code: "INVALID_REFERENCE_KIND",
            message: `Redirect target '${targetId}' must reference a page.`,
            relativePath: resource.relativePath,
            resourceIdentity: resource.identity,
          });
        }
      }

      const rowIds = collectCompositionRowIds(resource.value.children);
      if (Array.isArray(resource.value.states)) {
        for (const rawState of resource.value.states) {
          const rec = asRecord(rawState);
          const affected = Array.isArray(rec.affectedRowIds)
            ? rec.affectedRowIds
            : [];
          for (const rowId of affected) {
            if (
              typeof rowId === "string" &&
              rowId.trim() &&
              !rowIds.has(rowId.trim())
            ) {
              diagnostics.push({
                code: "MISSING_COMPOSITION_ROW",
                message: `Page state references missing composition row '${rowId}'.`,
                relativePath: resource.relativePath,
                resourceIdentity: resource.identity,
              });
            }
          }
        }
      }
    }

    if (resource.kind === "flow") {
      const flow = flowSpec(resource.value);
      const stepIds = new Set<string>();
      const stepMap = new Map<string, FlowStepSpec>();
      for (const step of flow.steps) {
        if (stepIds.has(step.id)) {
          diagnostics.push({
            code: "DUPLICATE_FLOW_STEP_ID",
            message: `Flow step ID '${step.id}' is duplicated.`,
            relativePath: resource.relativePath,
            resourceIdentity: resource.identity,
          });
        } else {
          stepIds.add(step.id);
          stepMap.set(step.id, step);
        }

        if (step.page) {
          const pageId = `${step.page.kind}:${step.page.id}`;
          const page = byIdentity.get(pageId);
          if (step.page.kind !== "page") {
            diagnostics.push({
              code: "INVALID_REFERENCE_KIND",
              message: `Flow step '${step.id}' page reference '${pageId}' must have kind 'page'.`,
              relativePath: resource.relativePath,
              resourceIdentity: resource.identity,
            });
          } else if (step.rowId && page) {
            const rows = collectCompositionRowIds(page.value.children);
            if (!rows.has(step.rowId)) {
              diagnostics.push({
                code: "MISSING_COMPOSITION_ROW",
                message: `Flow step '${step.id}' references missing composition row '${step.rowId}' on '${page.name}'.`,
                relativePath: resource.relativePath,
                resourceIdentity: resource.identity,
              });
            }
          }
        } else if (step.rowId) {
          diagnostics.push({
            code: "MISSING_COMPOSITION_ROW",
            message: `Flow step '${step.id}' specifies rowId '${step.rowId}' without a page reference.`,
            relativePath: resource.relativePath,
            resourceIdentity: resource.identity,
          });
        }

        if (step.endpoint && step.endpoint.kind !== "endpoint") {
          diagnostics.push({
            code: "INVALID_REFERENCE_KIND",
            message: `Flow step '${step.id}' endpoint reference must have kind 'endpoint'.`,
            relativePath: resource.relativePath,
            resourceIdentity: resource.identity,
          });
        }
      }

      if (flow.entryStepId && !stepIds.has(flow.entryStepId)) {
        diagnostics.push({
          code: "INVALID_FLOW_STEP_REF",
          message: `Flow entryStepId '${flow.entryStepId}' does not match any step.`,
          relativePath: resource.relativePath,
          resourceIdentity: resource.identity,
        });
      }

      const adj = new Map<string, string[]>();
      for (const tr of flow.transitions) {
        if (!stepIds.has(tr.from) || !stepIds.has(tr.to)) {
          diagnostics.push({
            code: "INVALID_FLOW_STEP_REF",
            message: `Flow transition '${tr.from} -> ${tr.to}' references a missing step.`,
            relativePath: resource.relativePath,
            resourceIdentity: resource.identity,
          });
          continue;
        }
        const list = adj.get(tr.from) ?? [];
        list.push(tr.to);
        adj.set(tr.from, list);
      }

      // Coverage advisories only when structured flow has steps and an entryStepId.
      if (
        flow.steps.length > 0 &&
        flow.entryStepId &&
        stepIds.has(flow.entryStepId)
      ) {
        const reachable = new Set<string>();
        const queue = [flow.entryStepId];
        while (queue.length > 0) {
          const cur = queue.shift()!;
          if (reachable.has(cur)) continue;
          reachable.add(cur);
          for (const next of adj.get(cur) ?? []) {
            if (!reachable.has(next)) queue.push(next);
          }
        }

        for (const step of flow.steps) {
          if (!reachable.has(step.id)) {
            diagnostics.push({
              code: "UNREACHABLE_FLOW_STEP",
              message: `Flow step '${step.label}' (${step.id}) is unreachable from entry '${flow.entryStepId}'.`,
              relativePath: resource.relativePath,
              resourceIdentity: resource.identity,
            });
          }
        }

        // Check which reachable steps can reach an explicit outcome.
        const canReachOutcome = new Set<string>();
        for (const step of flow.steps) {
          if (step.outcome && reachable.has(step.id)) {
            canReachOutcome.add(step.id);
          }
        }
        let changed = true;
        while (changed) {
          changed = false;
          for (const id of reachable) {
            if (canReachOutcome.has(id)) continue;
            if ((adj.get(id) ?? []).some((next) => canReachOutcome.has(next))) {
              canReachOutcome.add(id);
              changed = true;
            }
          }
        }

        for (const id of reachable) {
          const step = stepMap.get(id)!;
          const outs = adj.get(id) ?? [];
          if (outs.length === 0 && !step.outcome) {
            diagnostics.push({
              code: "UNTERMINATED_FLOW_BRANCH",
              message: `Reachable flow step '${step.label}' (${id}) stops without an explicit outcome.`,
              relativePath: resource.relativePath,
              resourceIdentity: resource.identity,
            });
          } else if (outs.length > 0 && !canReachOutcome.has(id)) {
            diagnostics.push({
              code: "FLOW_CYCLE_WITHOUT_OUTCOME",
              message: `Reachable flow step '${step.label}' (${id}) is in a branch or cycle with no route to an outcome.`,
              relativePath: resource.relativePath,
              resourceIdentity: resource.identity,
            });
          }
        }

        const hasWrite = flow.steps.some((step) =>
          (step.data ?? []).some((d) => d.role === "writes"),
        );
        if (hasWrite) {
          const hasSuccess = flow.steps.some(
            (s) => reachable.has(s.id) && s.outcome === "success",
          );
          const hasFailure = flow.steps.some(
            (s) => reachable.has(s.id) && s.outcome === "failure",
          );
          if (hasSuccess && !hasFailure) {
            diagnostics.push({
              code: "UNSPECIFIED_WRITE_FAILURE",
              message: `Flow '${resource.name}' documents a write with success outcome but no failure outcome.`,
              relativePath: resource.relativePath,
              resourceIdentity: resource.identity,
            });
          }
        }
      }
    }
  }

  return diagnostics;
}

export interface ProjectedFlowNode {
  readonly id: string;
  readonly step: FlowStepSpec;
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
  readonly isEntry: boolean;
  readonly layer: number;
}

export interface ProjectedFlowEdge {
  readonly id: string;
  readonly from: string;
  readonly to: string;
  readonly label?: string;
  readonly condition?: string;
  readonly isLoop: boolean;
  readonly path: string;
  readonly labelX: number;
  readonly labelY: number;
}

export interface ProjectedFlowGraph {
  readonly flowIdentity: string;
  readonly flowName: string;
  readonly nodes: readonly ProjectedFlowNode[];
  readonly edges: readonly ProjectedFlowEdge[];
  readonly width: number;
  readonly height: number;
}

/** Project a flow into layered step cards and labeled transition curves, supporting loops. */
export function projectSelectedFlow(
  flowResource: BlueprintResource,
): ProjectedFlowGraph {
  const spec = flowSpec(flowResource.value);
  const stepMap = new Map(spec.steps.map((s) => [s.id, s]));
  const adj = new Map<string, string[]>();
  for (const tr of spec.transitions) {
    if (!stepMap.has(tr.from) || !stepMap.has(tr.to)) continue;
    const list = adj.get(tr.from) ?? [];
    list.push(tr.to);
    adj.set(tr.from, list);
  }

  const layers = new Map<string, number>();
  const entryId =
    spec.entryStepId && stepMap.has(spec.entryStepId)
      ? spec.entryStepId
      : spec.steps[0]?.id;
  if (entryId) {
    const queue: string[] = [entryId];
    layers.set(entryId, 0);
    while (queue.length > 0) {
      const cur = queue.shift()!;
      const curLayer = layers.get(cur) ?? 0;
      for (const next of adj.get(cur) ?? []) {
        if (!layers.has(next)) {
          layers.set(next, curLayer + 1);
          queue.push(next);
        }
      }
    }
  }
  const maxConnectedLayer = [...layers.values()].reduce(
    (acc, l) => Math.max(acc, l),
    0,
  );
  const rowCounts = new Map<number, number>();
  const cardWidth = 228;
  const cardHeight = 86;
  const colGap = 296;
  const rowGap = 122;

  const nodes: ProjectedFlowNode[] = spec.steps.map((step) => {
    const layer = layers.get(step.id) ?? maxConnectedLayer + 1;
    const row = rowCounts.get(layer) ?? 0;
    rowCounts.set(layer, row + 1);
    return {
      id: step.id,
      step,
      x: 48 + layer * colGap,
      y: 56 + row * rowGap,
      width: cardWidth,
      height: cardHeight,
      isEntry: step.id === spec.entryStepId,
      layer,
    };
  });

  const nodeById = new Map(nodes.map((n) => [n.id, n]));
  const edges: ProjectedFlowEdge[] = spec.transitions.flatMap((tr, idx) => {
    const fromNode = nodeById.get(tr.from);
    const toNode = nodeById.get(tr.to);
    if (!fromNode || !toNode) return [];
    const isLoop = toNode.layer <= fromNode.layer;
    const x1 = fromNode.x + fromNode.width;
    const y1 = fromNode.y + fromNode.height / 2;
    const x2 = toNode.x;
    const y2 = toNode.y + toNode.height / 2;
    let path: string;
    let labelX: number;
    let labelY: number;
    if (!isLoop) {
      const curve = Math.max(36, Math.abs(x2 - x1) * 0.45);
      path = `M ${x1} ${y1} C ${x1 + curve} ${y1}, ${x2 - curve} ${y2}, ${x2} ${y2}`;
      labelX = (x1 + x2) / 2;
      labelY = (y1 + y2) / 2 - 8;
    } else {
      const loopTop = Math.min(fromNode.y, toNode.y) - 34;
      const sx = fromNode.x + fromNode.width / 2;
      const sy = fromNode.y;
      const ex = toNode.x + toNode.width / 2;
      const ey = toNode.y;
      path = `M ${sx} ${sy} C ${sx} ${loopTop}, ${ex} ${loopTop}, ${ex} ${ey}`;
      labelX = (sx + ex) / 2;
      labelY = loopTop + 10;
    }
    return [
      {
        id: tr.id ?? `${tr.from}->${tr.to}:${idx}`,
        from: tr.from,
        to: tr.to,
        ...(tr.label ? { label: tr.label } : {}),
        ...(tr.condition ? { condition: tr.condition } : {}),
        isLoop,
        path,
        labelX,
        labelY,
      },
    ];
  });

  const maxX = nodes.reduce((acc, n) => Math.max(acc, n.x + n.width + 64), 760);
  const maxY = nodes.reduce(
    (acc, n) => Math.max(acc, n.y + n.height + 64),
    420,
  );

  return {
    flowIdentity: flowResource.identity,
    flowName: flowResource.name,
    nodes,
    edges,
    width: maxX,
    height: maxY,
  };
}
