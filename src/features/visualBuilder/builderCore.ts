import type {
  StoryboardDocument,
  StoryboardStepDraft,
} from "../../lib/visualBuilder/types.ts";

export const MAX_UNDO_HISTORY = 50;

export interface StoryboardHistoryState {
  readonly present: StoryboardDocument;
  readonly past: readonly StoryboardDocument[];
  readonly future: readonly StoryboardDocument[];
}

export function createHistoryState(
  initial: StoryboardDocument,
): StoryboardHistoryState {
  return {
    present: initial,
    past: [],
    future: [],
  };
}

export function commitStoryboardEdit(
  state: StoryboardHistoryState,
  nextDoc: StoryboardDocument,
): StoryboardHistoryState {
  const past = [...state.past, state.present].slice(-MAX_UNDO_HISTORY);
  return {
    present: nextDoc,
    past,
    future: [],
  };
}

export function undoStoryboard(
  state: StoryboardHistoryState,
): StoryboardHistoryState {
  if (state.past.length === 0) return state;
  const previous = state.past[state.past.length - 1]!;
  return {
    present: previous,
    past: state.past.slice(0, -1),
    future: [state.present, ...state.future].slice(0, MAX_UNDO_HISTORY),
  };
}

export function redoStoryboard(
  state: StoryboardHistoryState,
): StoryboardHistoryState {
  if (state.future.length === 0) return state;
  const next = state.future[0]!;
  return {
    present: next,
    past: [...state.past, state.present].slice(-MAX_UNDO_HISTORY),
    future: state.future.slice(1),
  };
}

export function cloneStepDraft(
  base: StoryboardStepDraft,
  newId: string,
): StoryboardStepDraft {
  return {
    ...base,
    id: newId,
    explanation: `${base.explanation} (copy)`,
    ...(base.array ? { array: { ...base.array } } : {}),
    ...(base.graph ? { graph: { ...base.graph } } : {}),
    ...(base.dp ? { dp: { ...base.dp } } : {}),
  };
}

export function moveStepDraft(
  steps: readonly StoryboardStepDraft[],
  fromIndex: number,
  delta: -1 | 1,
): StoryboardStepDraft[] {
  const toIndex = fromIndex + delta;
  if (
    fromIndex < 0 ||
    fromIndex >= steps.length ||
    toIndex < 0 ||
    toIndex >= steps.length
  ) {
    return [...steps];
  }
  const copy = [...steps];
  const moved = copy.splice(fromIndex, 1)[0]!;
  copy.splice(toIndex, 0, moved);
  return copy;
}

export function removeStepDraft(
  steps: readonly StoryboardStepDraft[],
  index: number,
): StoryboardStepDraft[] {
  if (steps.length <= 1 || index < 0 || index >= steps.length) {
    return [...steps];
  }
  return steps.filter((_, i) => i !== index);
}
