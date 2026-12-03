import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  importCharacterFromGltf,
  installImportedCharacterFiles,
  loadCharacterImportPreview,
  registerImportedCharacter,
} from "../import";

const { invokeTimedMock } = vi.hoisted(() => ({
  invokeTimedMock: vi.fn(),
}));

vi.mock("@/commands/invokeTimed", () => ({
  invokeTimed: (...args: unknown[]) => invokeTimedMock(...args),
}));

describe("import commands", () => {
  beforeEach(() => {
    invokeTimedMock.mockReset();
  });

  it("returns the full multi-LGO result when importing a character glTF", async () => {
    const importResult = {
      lab_file: "E:/client/pko-tools/imports/character/animation/0003.lab",
      lgo_file:
        "E:/client/pko-tools/imports/character/model/character/0000030000.lgo",
      lgo_files: [
        "E:/client/pko-tools/imports/character/model/character/0000030000.lgo",
        "E:/client/pko-tools/imports/character/model/character/0000030001.lgo",
      ],
      texture_files: [
        "E:/client/pko-tools/imports/character/texture/character/0000030000.bmp",
      ],
      import_dir: "E:/client/pko-tools/imports/character",
      mesh_count: 2,
    };
    invokeTimedMock.mockResolvedValueOnce(importResult);

    const result = await importCharacterFromGltf(
      3,
      "E:/client/pko-tools/imports/source/phyllis.gltf",
    );

    expect(invokeTimedMock).toHaveBeenCalledWith("import_character_from_gltf", {
      modelId: 3,
      filePath: "E:/client/pko-tools/imports/source/phyllis.gltf",
    });
    expect(result).toBe(importResult);
  });

  it("passes every staged LGO file when installing imported character files", async () => {
    const lgoFiles = [
      "E:/client/pko-tools/imports/character/model/character/0000030000.lgo",
      "E:/client/pko-tools/imports/character/model/character/0000030001.lgo",
    ];
    const textureFiles = [
      "E:/client/pko-tools/imports/character/texture/character/0000030000.bmp",
    ];
    invokeTimedMock.mockResolvedValueOnce({
      installed_files: [],
      installed_count: 4,
    });

    await installImportedCharacterFiles(
      "project-1",
      "E:/client/pko-tools/imports/character/animation/0003.lab",
      lgoFiles,
      textureFiles,
      true,
    );

    expect(invokeTimedMock).toHaveBeenCalledWith("install_imported_character_files", {
      projectId: "project-1",
      labFile: "E:/client/pko-tools/imports/character/animation/0003.lab",
      lgoFiles,
      textureFiles,
      overwrite: true,
    });
  });

  it("passes every staged LGO file when loading a character import preview", async () => {
    const lgoFiles = [
      "E:/client/pko-tools/imports/character/model/character/0000030000.lgo",
      "E:/client/pko-tools/imports/character/model/character/0000030001.lgo",
    ];
    invokeTimedMock.mockResolvedValueOnce("{}");

    await loadCharacterImportPreview(
      "E:/client/pko-tools/imports/character/animation/0003.lab",
      lgoFiles,
    );

    expect(invokeTimedMock).toHaveBeenCalledWith("load_character_import_preview", {
      labFile: "E:/client/pko-tools/imports/character/animation/0003.lab",
      lgoFiles,
    });
  });

  it("passes mesh count when registering an imported character", async () => {
    invokeTimedMock.mockResolvedValueOnce({ character_id: 901 });

    await registerImportedCharacter("project-1", 901, "Imported Phyllis", 5);

    expect(invokeTimedMock).toHaveBeenCalledWith("register_imported_character", {
      projectId: "project-1",
      modelId: 901,
      name: "Imported Phyllis",
      meshCount: 5,
    });
  });
});
