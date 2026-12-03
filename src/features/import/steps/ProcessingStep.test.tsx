import { render, waitFor } from "@testing-library/react";
import { Provider, createStore } from "jotai";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { importWizardStateAtom } from "@/store/import";
import { INITIAL_WIZARD_STATE } from "@/types/import";
import { ProcessingStep } from "./ProcessingStep";

const commandMocks = vi.hoisted(() => ({
  importCharacterFromGltf: vi.fn(),
  importItemFromGltf: vi.fn(),
}));

vi.mock("@/commands/import", () => ({
  importCharacterFromGltf: commandMocks.importCharacterFromGltf,
}));

vi.mock("@/commands/item", () => ({
  importItemFromGltf: commandMocks.importItemFromGltf,
}));

describe("ProcessingStep", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("stores every generated character LGO file in the wizard result", async () => {
    const lgoFiles = [
      "E:/client/pko-tools/imports/character/model/character/0000030000.lgo",
      "E:/client/pko-tools/imports/character/model/character/0000030001.lgo",
    ];
    commandMocks.importCharacterFromGltf.mockResolvedValue({
      lab_file: "E:/client/pko-tools/imports/character/animation/0003.lab",
      lgo_file: "",
      lgo_files: lgoFiles,
      texture_files: [
        "E:/client/pko-tools/imports/character/texture/character/0000030000.bmp",
      ],
      import_dir: "E:/client/pko-tools/imports/character",
      mesh_count: 2,
    });
    const store = createStore();
    store.set(importWizardStateAtom, {
      ...INITIAL_WIZARD_STATE,
      step: "processing",
      importType: "character",
      filePath: "E:/work/ami.gltf",
      fileName: "ami.gltf",
      modelId: "3",
      characterName: "Ami",
    });

    render(
      <Provider store={store}>
        <ProcessingStep />
      </Provider>,
    );

    await waitFor(() => {
      const state = store.get(importWizardStateAtom);
      expect(state.step).toBe("result");
      expect(state.result?.lab_file).toBe(
        "E:/client/pko-tools/imports/character/animation/0003.lab",
      );
      expect(state.result?.lgo_file).toBe("");
      expect(state.result?.lgo_files).toEqual(lgoFiles);
      expect(state.result?.mesh_count).toBe(2);
    });
    expect(commandMocks.importCharacterFromGltf).toHaveBeenCalledWith(
      3,
      "E:/work/ami.gltf",
    );
  });
});
