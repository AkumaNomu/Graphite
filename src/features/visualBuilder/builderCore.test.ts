import assert from "node:assert/strict";
import test from "node:test";

import { createDefaultStoryboard } from "../../lib/visualBuilder/index.ts";
import {
  cloneStepDraft,
  commitStoryboardEdit,
  createHistoryState,
  moveStepDraft,
  redoStoryboard,
  removeStepDraft,
  undoStoryboard,
} from "./builderCore.ts";

test("builderCore handles storyboard step duplication, reordering, deletion, and undo/redo", () => {
  const initial = createDefaultStoryboard("array");
  let history = createHistoryState(initial);

  const duplicated = cloneStepDraft(initial.steps[1]!, "st-copy");
  history = commitStoryboardEdit(history, {
    ...history.present,
    steps: [...history.present.steps, duplicated],
  });
  assert.equal(history.present.steps.length, initial.steps.length + 1);

  const moved = moveStepDraft(
    history.present.steps,
    history.present.steps.length - 1,
    -1,
  );
  assert.equal(moved[moved.length - 2]?.id, "st-copy");

  history = undoStoryboard(history);
  assert.equal(history.present.steps.length, initial.steps.length);

  history = redoStoryboard(history);
  assert.equal(history.present.steps.length, initial.steps.length + 1);

  const shrunk = removeStepDraft(history.present.steps, 0);
  assert.equal(shrunk.length, initial.steps.length);
  // Cannot remove the sole remaining step
  const single = removeStepDraft([shrunk[0]!], 0);
  assert.equal(single.length, 1);
});
