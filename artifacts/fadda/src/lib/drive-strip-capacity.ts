/** Zero total is the drive-list API's unavailable-capacity sentinel. */
export function projectDriveStripCapacity(totalBytes: number, usedBytes: number, freeBytes: number) {
  if (totalBytes === 0) return null;
  return { freeBytes, usedFraction: usedBytes / totalBytes };
}
