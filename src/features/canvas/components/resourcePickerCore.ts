export interface ResourcePickerOption {
  identity: string;
  name: string;
  kind: string;
}

export function filterResourcePickerOptions(
  options: readonly ResourcePickerOption[],
  query: string,
): ResourcePickerOption[] {
  const terms = query.trim().toLocaleLowerCase().split(/\s+/).filter(Boolean);
  if (!terms.length) return [...options];
  return options.filter((option) => {
    const text =
      `${option.name} ${option.kind} ${option.identity}`.toLocaleLowerCase();
    return terms.every((term) => text.includes(term));
  });
}
