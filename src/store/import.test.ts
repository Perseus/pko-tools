import { createStore } from "jotai";
import { describe, expect, it } from "vitest";
import { canGoNextAtom, importWizardStateAtom } from "./import";
import { INITIAL_WIZARD_STATE, type ValidationReport } from "@/types/import";

function validationReport(overrides: Partial<ValidationReport> = {}): ValidationReport {
  return {
    items: [],
    is_valid: true,
    error_count: 0,
    warning_count: 0,
    info_count: 0,
    ...overrides,
  };
}

describe("import wizard navigation", () => {
  it("allows character configuration to continue with model 0", () => {
    const store = createStore();
    store.set(importWizardStateAtom, {
      ...INITIAL_WIZARD_STATE,
      step: "configuration",
      importType: "character",
      modelId: "0",
    });

    expect(store.get(canGoNextAtom)).toBe(true);
  });

  it("does not allow item configuration to continue with model 0", () => {
    const store = createStore();
    store.set(importWizardStateAtom, {
      ...INITIAL_WIZARD_STATE,
      step: "configuration",
      importType: "item",
      modelId: "0",
    });

    expect(store.get(canGoNextAtom)).toBe(false);
  });

  it("does not allow preview to continue while validation has errors", () => {
    const store = createStore();
    store.set(importWizardStateAtom, {
      ...INITIAL_WIZARD_STATE,
      step: "preview",
      validationReport: validationReport({
        is_valid: false,
        error_count: 1,
        items: [
          {
            code: "missing-skin",
            message: "Character imports require skinning data.",
            severity: "error",
            category: "skeleton",
            auto_fixable: false,
          },
        ],
      }),
    });

    expect(store.get(canGoNextAtom)).toBe(false);
  });

  it("allows preview to continue when validation has warnings but no errors", () => {
    const store = createStore();
    store.set(importWizardStateAtom, {
      ...INITIAL_WIZARD_STATE,
      step: "preview",
      validationReport: validationReport({
        is_valid: true,
        warning_count: 1,
        items: [
          {
            code: "large-mesh",
            message: "Mesh is larger than typical PKO characters.",
            severity: "warning",
            category: "mesh",
            auto_fixable: false,
          },
        ],
      }),
    });

    expect(store.get(canGoNextAtom)).toBe(true);
  });
});
