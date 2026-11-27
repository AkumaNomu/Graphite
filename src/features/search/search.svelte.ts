import {
  classifyError,
  type StructuredError,
} from "../../lib/errors/appError.ts";
import {
  getSearchIndexStatus,
  rebuildSearchIndex,
  searchWorkspace,
} from "../../lib/ipc/search.ts";
import type {
  SearchHit,
  SearchIndexStatus,
  SearchKind,
} from "../../lib/ipc/types.ts";
import { groupSearchHits } from "./searchCore.ts";

export function createSearchController() {
  let query = $state("");
  let kindFilter = $state<SearchKind>("all");
  let hits = $state<SearchHit[]>([]);
  let indexStatus = $state<SearchIndexStatus | null>(null);
  let searching = $state(false);
  let rebuilding = $state(false);
  let error = $state<StructuredError | null>(null);

  const groupedHits = $derived(groupSearchHits(hits));

  async function refreshStatus(): Promise<void> {
    try {
      indexStatus = await getSearchIndexStatus();
    } catch (err) {
      error = classifyError(err, { source: "feature:search:status" });
    }
  }

  async function runSearch(
    nextQuery = query,
    nextKind = kindFilter,
  ): Promise<void> {
    query = nextQuery;
    kindFilter = nextKind;
    if (!nextQuery.trim()) {
      hits = [];
      return;
    }

    searching = true;
    error = null;
    try {
      const resp = await searchWorkspace(nextQuery, nextKind, 50);
      hits = [...resp.hits];
    } catch (err) {
      error = classifyError(err, { source: "feature:search:query" });
    } finally {
      searching = false;
    }
  }

  async function rebuildIndex(): Promise<void> {
    rebuilding = true;
    error = null;
    try {
      indexStatus = await rebuildSearchIndex();
      if (query.trim()) {
        await runSearch(query, kindFilter);
      }
    } catch (err) {
      error = classifyError(err, { source: "feature:search:rebuild" });
    } finally {
      rebuilding = false;
    }
  }

  return {
    get query() {
      return query;
    },
    set query(v: string) {
      query = v;
    },
    get kindFilter() {
      return kindFilter;
    },
    set kindFilter(v: SearchKind) {
      kindFilter = v;
    },
    get hits() {
      return hits;
    },
    get groupedHits() {
      return groupedHits;
    },
    get indexStatus() {
      return indexStatus;
    },
    get searching() {
      return searching;
    },
    get rebuilding() {
      return rebuilding;
    },
    get error() {
      return error;
    },
    clearError: () => {
      error = null;
    },
    refreshStatus,
    runSearch,
    rebuildIndex,
  };
}
