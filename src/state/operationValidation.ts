// Guarda de tipos pura para validar histórico vindo de JSON (sem cast inseguro).
// Só importa tipos (`import type`) — zero dependência em runtime de lastOperation.ts.

import type { LastOperation, LastOperationItem } from "./lastOperation";
import type { DeleteStatus } from "../api";

type OperationShape = LastOperation;

const STATUSES: readonly DeleteStatus[] = [
  "deleted",
  "recycled",
  "simulated",
  "protected",
  "permissionDenied",
  "inUse",
  "notFound",
  "failed",
];

function isValidItem(value: unknown): value is LastOperationItem {
  if (typeof value !== "object" || value === null) return false;
  const item = value as Record<string, unknown>;
  return (
    typeof item.path === "string" &&
    typeof item.category === "string" &&
    typeof item.freedBytes === "number" &&
    Number.isFinite(item.freedBytes) &&
    (item.sizeBytes === undefined ||
      (typeof item.sizeBytes === "number" && Number.isFinite(item.sizeBytes))) &&
    (item.detail === null || typeof item.detail === "string") &&
    (item.reason === undefined ||
      item.reason === null ||
      typeof item.reason === "string") &&
    typeof item.status === "string" &&
    (STATUSES as readonly string[]).includes(item.status)
  );
}

export function isLastOperation(value: unknown): value is OperationShape {
  if (typeof value !== "object" || value === null) return false;
  const op = value as Record<string, unknown>;
  return (
    typeof op.source === "string" &&
    typeof op.finishedAt === "number" &&
    Number.isFinite(op.finishedAt) &&
    Array.isArray(op.items) &&
    op.items.every(isValidItem)
  );
}

export function filterLastOperations(values: unknown[], limit = 20): OperationShape[] {
  return values.filter(isLastOperation).slice(0, limit);
}
