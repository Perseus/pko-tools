import { render, screen } from "@testing-library/react";
import { Provider, createStore } from "jotai";
import { describe, expect, it } from "vitest";
import { importWizardStateAtom } from "@/store/import";
import { INITIAL_WIZARD_STATE } from "@/types/import";
import { PreviewStep } from "./PreviewStep";

describe("PreviewStep", () => {
  it("shows why validation errors block import", () => {
    const store = createStore();
    store.set(importWizardStateAtom, {
      ...INITIAL_WIZARD_STATE,
      step: "preview",
      validationReport: {
        items: [
          {
            code: "missing-skin",
            message: "Character imports require skinning data.",
            severity: "error",
            category: "skeleton",
            auto_fixable: false,
          },
        ],
        is_valid: false,
        error_count: 1,
        warning_count: 0,
        info_count: 0,
      },
    });

    render(
      <Provider store={store}>
        <PreviewStep />
      </Provider>,
    );

    expect(
      screen.getByText(/Resolve validation errors before importing/i),
    ).toBeInTheDocument();
  });
});
