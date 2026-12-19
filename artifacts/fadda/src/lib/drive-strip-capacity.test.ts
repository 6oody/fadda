import assert from "node:assert/strict";
import { test } from "node:test";
import { isDriveStripAggregatePartial, projectDriveStripCapacity } from "./drive-strip-capacity.ts";

test("drive strip distinguishes unavailable capacity from measured zero free bytes", () => {
  assert.equal(projectDriveStripCapacity(0, 0, 0), null);
  assert.deepEqual(projectDriveStripCapacity(1024, 1024, 0), {
    freeBytes: 0,
    usedFraction: 1,
  });
  assert.deepEqual(projectDriveStripCapacity(1024, 256, 768), {
    freeBytes: 768,
    usedFraction: 0.25,
  });
});

test("All badges only a partial known aggregate, not all-known or unavailable aggregates", () => {
  const known = { totalBytes: 1024 };
  const unknown = { totalBytes: 0 };
  assert.equal(isDriveStripAggregatePartial(1024, [known, unknown]), true);
  assert.equal(isDriveStripAggregatePartial(2048, [known, known]), false);
  assert.equal(isDriveStripAggregatePartial(0, [unknown, unknown]), false);
});
