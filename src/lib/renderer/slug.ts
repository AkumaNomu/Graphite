/**
 * Generates deterministic, per-document unique heading IDs compatible with Unicode text.
 */
export function createSlugger() {
  const seen = new Map<string, number>();

  return function slugify(text: string): string {
    const normalized = text
      .trim()
      .toLowerCase()
      .normalize("NFKD")
      .replace(/[\u0300-\u036f]/g, "")
      .replace(/[^\p{L}\p{N}\s-]/gu, "")
      .replace(/\s+/g, "-")
      .replace(/-+/g, "-")
      .replace(/^-|-$/g, "");

    const base = normalized || "section";
    const count = seen.get(base) ?? 0;
    seen.set(base, count + 1);
    return count === 0 ? base : `${base}-${count}`;
  };
}
