import {
  ApplicationError,
  classifyError,
  type StructuredError,
} from "../lib/errors/appError.ts";

export interface NavigationCoreOptions<TId extends string> {
  readonly defaultId: TId;
  readonly validIds: readonly TId[];
  readonly maxHistory?: number;
}

export interface NavigationSnapshot<TId extends string> {
  readonly activeId: TId;
  readonly history: readonly TId[];
  readonly lastError: StructuredError | null;
}

/**
 * Pure, testable internal navigation state machine for registered feature views.
 */
export function createNavigationCore<TId extends string>(
  options: NavigationCoreOptions<TId>,
) {
  const validSet = new Set<string>(options.validIds);
  if (!validSet.has(options.defaultId)) {
    throw new ApplicationError(
      "INVALID_DEFAULT_FEATURE",
      `Default feature '${options.defaultId}' is not registered.`,
      false,
    );
  }

  const maxHistory = options.maxHistory ?? 25;
  let activeId: TId = options.defaultId;
  let history: TId[] = [];
  let lastError: StructuredError | null = null;

  function isValidDestination(targetId: string): targetId is TId {
    return validSet.has(targetId);
  }

  function navigate(targetId: string): boolean {
    if (!isValidDestination(targetId)) {
      lastError = classifyError(
        new ApplicationError(
          "INVALID_NAVIGATION_TARGET",
          `Cannot navigate to unregistered view '${targetId}'.`,
        ),
        { source: "app:navigation" },
      );
      return false;
    }

    lastError = null;
    if (targetId === activeId) {
      return true;
    }

    history = [...history, activeId].slice(-maxHistory);
    activeId = targetId;
    return true;
  }

  function goBack(): boolean {
    const previous = history.at(-1);
    if (!previous) {
      return false;
    }

    lastError = null;
    history = history.slice(0, -1);
    activeId = previous;
    return true;
  }

  function restoreInitial(targetId: string): boolean {
    if (!isValidDestination(targetId)) {
      return false;
    }
    lastError = null;
    history = [];
    activeId = targetId;
    return true;
  }

  function clearError(): void {
    lastError = null;
  }

  function getSnapshot(): NavigationSnapshot<TId> {
    return {
      activeId,
      history,
      lastError,
    };
  }

  return {
    isValidDestination,
    navigate,
    restoreInitial,
    goBack,
    clearError,
    getSnapshot,
  };
}
