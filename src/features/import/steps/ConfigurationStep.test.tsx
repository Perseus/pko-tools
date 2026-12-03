import { render, screen, waitFor } from "@testing-library/react";
import { Provider, createStore } from "jotai";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { currentProjectAtom } from "@/store/project";
import { importWizardStateAtom } from "@/store/import";
import { INITIAL_WIZARD_STATE } from "@/types/import";
import { ConfigurationStep } from "./ConfigurationStep";

const importCommandMocks = vi.hoisted(() => ({
  checkModelIdAvailable: vi.fn(),
  getNextAvailableModelId: vi.fn(),
}));

vi.mock("@/commands/import", () => ({
  checkModelIdAvailable: importCommandMocks.checkModelIdAvailable,
  getNextAvailableModelId: importCommandMocks.getNextAvailableModelId,
}));

function renderConfigurationStep(
  overrides: Partial<typeof INITIAL_WIZARD_STATE> = {},
  options: { withProject?: boolean } = {},
) {
  const store = createStore();
  if (options.withProject ?? true) {
    store.set(currentProjectAtom, {
      id: "project-1",
      name: "Golden Client",
      projectDirectory: "E:/gamedev/mp-client-source/Client/client",
    });
  }
  store.set(importWizardStateAtom, {
    ...INITIAL_WIZARD_STATE,
    step: "configuration",
    importType: "character",
    ...overrides,
  });

  return render(
    <Provider store={store}>
      <ConfigurationStep />
    </Provider>,
  );
}

describe("ConfigurationStep", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    importCommandMocks.checkModelIdAvailable.mockResolvedValue(true);
    importCommandMocks.getNextAvailableModelId.mockResolvedValue(900);
  });

  it("prefills the PKO source model ID when mesh analysis can infer it", async () => {
    renderConfigurationStep({
      meshAnalysis: {
        vertex_count: 0,
        triangle_count: 0,
        index_count: 0,
        material_count: 0,
        subset_count: 0,
        bone_count: 0,
        has_normals: true,
        has_texcoords: true,
        has_vertex_colors: false,
        has_skinning: true,
        bounding_sphere_count: 0,
        dummy_count: 0,
        pko_metadata_detected: true,
        coordinate_space_hint: "pko_native",
        pko_model_part_count: 5,
        pko_suggested_model_id: 0,
        pko_lab_source_preserved: true,
        warnings: [],
      },
    });

    await waitFor(() => {
      expect(screen.getByDisplayValue("0")).toBeInTheDocument();
    });
    expect(importCommandMocks.getNextAvailableModelId).not.toHaveBeenCalled();
  });

  it("falls back to the next available model ID without a PKO suggestion", async () => {
    renderConfigurationStep();

    await waitFor(() => {
      expect(screen.getByDisplayValue("900")).toBeInTheDocument();
    });
    expect(importCommandMocks.getNextAvailableModelId).toHaveBeenCalledWith(
      "project-1",
    );
  });

  it("does not show scale for character imports because character scaling is not applied", () => {
    renderConfigurationStep({}, { withProject: false });

    expect(screen.queryByText("Scale Factor")).not.toBeInTheDocument();
  });

  it("shows scale for item imports", () => {
    renderConfigurationStep(
      {
        importType: "item",
        modelId: "1",
      },
      { withProject: false },
    );

    expect(screen.getByText("Scale Factor")).toBeInTheDocument();
  });
});
