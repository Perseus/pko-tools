import type { ImportType } from "@/types/import";

export const MAX_IMPORT_MODEL_ID = 9999;

export function minimumModelIdForImport(importType: ImportType): number {
  return importType === "character" ? 0 : 1;
}

export function parseImportModelId(
  value: string,
  importType: ImportType
): number | null {
  const trimmed = value.trim();
  if (trimmed.length === 0) return null;

  const parsed = Number(trimmed);
  if (!Number.isInteger(parsed)) return null;
  if (parsed < minimumModelIdForImport(importType)) return null;
  if (parsed > MAX_IMPORT_MODEL_ID) return null;

  return parsed;
}

export function isImportModelIdValid(
  value: string,
  importType: ImportType
): boolean {
  return parseImportModelId(value, importType) !== null;
}
