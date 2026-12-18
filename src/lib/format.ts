// Formatação partilhada (PT-PT).
export function formatSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let value = bytes / 1024;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${value.toLocaleString("pt-PT", { maximumFractionDigits: 1 })} ${units[unit]}`;
}

export function formatCount(value: number): string {
  return value.toLocaleString("pt-PT");
}
