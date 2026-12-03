import { describe, expect, it } from "vitest";
import {
  isImportModelIdValid,
  minimumModelIdForImport,
  parseImportModelId,
} from "./modelId";

describe("import model ID validation", () => {
  it("allows character model 0 for main-character roundtrips", () => {
    expect(minimumModelIdForImport("character")).toBe(0);
    expect(parseImportModelId("0", "character")).toBe(0);
    expect(isImportModelIdValid("0000", "character")).toBe(true);
  });

  it("keeps item model IDs positive", () => {
    expect(minimumModelIdForImport("item")).toBe(1);
    expect(parseImportModelId("0", "item")).toBeNull();
    expect(isImportModelIdValid("1", "item")).toBe(true);
  });

  it("rejects empty, fractional, negative, and overlong client IDs", () => {
    expect(parseImportModelId("", "character")).toBeNull();
    expect(parseImportModelId("3.5", "character")).toBeNull();
    expect(parseImportModelId("-1", "character")).toBeNull();
    expect(parseImportModelId("10000", "character")).toBeNull();
  });
});
