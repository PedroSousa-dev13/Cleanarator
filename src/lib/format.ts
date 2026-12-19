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

// Ano a 4 dígitos, por coerência com as datas de instalação (Programas).
const dateTimeFormatter = new Intl.DateTimeFormat("pt-PT", {
  day: "2-digit",
  month: "2-digit",
  year: "numeric",
  hour: "2-digit",
  minute: "2-digit",
});

/** Data/hora PT-PT curta (ex.: «18/12/2026, 14:30») a partir de ms epoch. */
export function formatDateTime(ms: number): string {
  return dateTimeFormatter.format(ms);
}
