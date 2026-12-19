/** Zero total is the drive-list API's unavailable-capacity sentinel. */
export function projectDriveStripCapacity(totalBytes: number, usedBytes: number, freeBytes: number) {
  if (totalBytes === 0) return null;
  return { freeBytes, usedFraction: usedBytes / totalBytes };
}

/** A nonempty aggregate can still exclude discovered drives with unknown capacity. */
export function isDriveStripAggregatePartial(
  totalBytes: number,
  drives: readonly { totalBytes: number }[],
): boolean {
  return totalBytes > 0 && drives.some((drive) => drive.totalBytes === 0);
}
