export interface ResourceListRange {
  readonly start: number;
  readonly end: number;
}

export function computeResourceListRange(
  totalCount: number,
  scrollTop: number,
  viewportHeight: number,
  rowHeight = 48,
  overscanRows = 8,
): ResourceListRange {
  const count = Math.max(
    0,
    Math.floor(Number.isFinite(totalCount) ? totalCount : 0),
  );
  const row = Math.max(1, Number.isFinite(rowHeight) ? rowHeight : 48);
  const overscan = Math.max(
    0,
    Math.floor(Number.isFinite(overscanRows) ? overscanRows : 8),
  );
  const height = Math.max(
    0,
    Number.isFinite(viewportHeight) ? viewportHeight : 0,
  );
  const maxOffset = Math.max(0, count * row - height);
  const offset = Math.min(
    maxOffset,
    Math.max(0, Number.isFinite(scrollTop) ? scrollTop : 0),
  );
  const start = Math.min(
    count,
    Math.max(0, Math.floor(offset / row) - overscan),
  );
  const end = Math.max(
    start,
    Math.min(count, start + Math.ceil(height / row) + overscan * 2),
  );
  return { start, end };
}
