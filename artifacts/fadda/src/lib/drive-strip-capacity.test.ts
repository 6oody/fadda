import assert from "node:assert/strict";
import { test } from "node:test";
import { projectDriveStripCapacity } from "./drive-strip-capacity.ts";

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
