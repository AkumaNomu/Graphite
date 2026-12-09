export type SettingsCategory =
  | "appearance"
  | "typeset"
  | "shortcuts"
  | "system"
  | "integrations"
  | "storage";

export function formatLocalTimestamp(value: string): string {
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return "Unknown";
  return new Intl.DateTimeFormat(undefined, {
    dateStyle: "medium",
    timeStyle: "short",
  }).format(date);
}

export function parseUiScale(value: string | null): number {
  if (value === null) return 100;
  const scale = Number(value);
  return [90, 100, 110, 120].includes(scale) ? scale : 100;
}
