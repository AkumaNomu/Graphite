import { invokeCommand } from "./client.ts";
import type { SearchIndexStatus, SearchKind, SearchResponse } from "./types.ts";

export function searchWorkspace(
  query: string,
  kind?: SearchKind,
  limit = 40,
): Promise<SearchResponse> {
  return invokeCommand<
    SearchResponse,
    { query: string; kind?: string; limit?: number }
  >("search_workspace", {
    query,
    ...(kind && kind !== "all" ? { kind } : {}),
    limit,
  });
}

export function rebuildSearchIndex(): Promise<SearchIndexStatus> {
  return invokeCommand<SearchIndexStatus>("rebuild_search_index");
}

export function getSearchIndexStatus(): Promise<SearchIndexStatus> {
  return invokeCommand<SearchIndexStatus>("get_search_index_status");
}
