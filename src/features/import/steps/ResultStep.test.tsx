import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { Provider, createStore } from "jotai";
import { MemoryRouter } from "react-router";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { currentProjectAtom } from "@/store/project";
import { importWizardStateAtom } from "@/store/import";
import { INITIAL_WIZARD_STATE } from "@/types/import";
import { ResultStep } from "./ResultStep";

const importCommandMocks = vi.hoisted(() => ({
  checkModelIdAvailable: vi.fn(),
  checkImportedCharacterClientCompatibility: vi.fn(),
  installImportedCharacterFiles: vi.fn(),
  registerImportedCharacter: vi.fn(),
  loadModelPreview: vi.fn(),
  loadCharacterImportPreview: vi.fn(),
}));

vi.mock("@/commands/import", () => ({
  checkModelIdAvailable: importCommandMocks.checkModelIdAvailable,
  checkImportedCharacterClientCompatibility:
    importCommandMocks.checkImportedCharacterClientCompatibility,
  installImportedCharacterFiles: importCommandMocks.installImportedCharacterFiles,
  registerImportedCharacter: importCommandMocks.registerImportedCharacter,
  loadModelPreview: importCommandMocks.loadModelPreview,
  loadCharacterImportPreview: importCommandMocks.loadCharacterImportPreview,
}));

vi.mock("@/commands/item", () => ({
  createWorkbench: vi.fn(),
  listWorkbenches: vi.fn(),
  loadWorkbench: vi.fn(),
}));

vi.mock("@/commands/invokeTimed", () => ({
  invokeTimed: vi.fn(),
}));

vi.mock("@/hooks/use-toast", () => ({
  toast: vi.fn(),
}));

function renderResultStep(
  modelId = "0",
  resultOverrides: Partial<NonNullable<typeof INITIAL_WIZARD_STATE.result>> = {},
) {
  const store = createStore();
  const result = {
    lab_file: "E:/client/pko-tools/imports/character/animation/0000.lab",
    lgo_file: "E:/client/pko-tools/imports/character/model/character/0000000000.lgo",
    lgo_files: [
      "E:/client/pko-tools/imports/character/model/character/0000000000.lgo",
    ],
    texture_files: [],
    import_dir: "E:/client/pko-tools/imports/character",
    mesh_count: 1,
    ...resultOverrides,
  };

  store.set(currentProjectAtom, {
    id: "project-1",
    name: "Golden Client",
    projectDirectory: "E:/gamedev/mp-client-source/Client/client",
  });
  store.set(importWizardStateAtom, {
    ...INITIAL_WIZARD_STATE,
    step: "result",
    importType: "character",
    modelId,
    characterName: "Imported Lance",
    result,
  });

  return render(
    <MemoryRouter>
      <Provider store={store}>
        <ResultStep />
      </Provider>
    </MemoryRouter>,
  );
}

describe("ResultStep", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    importCommandMocks.checkModelIdAvailable.mockResolvedValue(true);
    importCommandMocks.installImportedCharacterFiles.mockResolvedValue({
      installed_files: [],
      installed_count: 2,
    });
    importCommandMocks.checkImportedCharacterClientCompatibility.mockResolvedValue({
      model_id: 900,
      compatible: false,
      character_id: null,
      character_name: null,
      animation_file: null,
      lgo_files: [],
      texture_files: [],
      errors: ["CharacterInfo.txt has no row for model ID 900"],
      warnings: [],
    });
    importCommandMocks.registerImportedCharacter.mockResolvedValue({
      character_id: 900,
    });
  });

  it("treats an existing character ID as a file replacement flow", async () => {
    importCommandMocks.checkModelIdAvailable.mockResolvedValue(false);

    renderResultStep("0");

    await waitFor(() => {
      expect(
        screen.getByText(/CharacterInfo\.txt already has model ID 0/i),
      ).toBeInTheDocument();
    });

    expect(
      screen.queryByRole("button", { name: /Register in CharacterInfo\.txt/i }),
    ).not.toBeInTheDocument();
    expect(
      screen.getByRole("checkbox", { name: /Replace existing client files/i }),
    ).toBeChecked();
  });

  it("does not show the new-registration part limit for existing six-part replacements", async () => {
    importCommandMocks.checkModelIdAvailable.mockResolvedValue(false);

    renderResultStep("3", {
      lgo_files: [
        "E:/client/pko-tools/imports/character/model/character/0000030000.lgo",
        "E:/client/pko-tools/imports/character/model/character/0000030001.lgo",
        "E:/client/pko-tools/imports/character/model/character/0000031001.lgo",
        "E:/client/pko-tools/imports/character/model/character/0000031002.lgo",
        "E:/client/pko-tools/imports/character/model/character/0000031003.lgo",
        "E:/client/pko-tools/imports/character/model/character/0000031004.lgo",
      ],
      mesh_count: 6,
    });

    await waitFor(() => {
      expect(
        screen.getByText(/CharacterInfo\.txt already has model ID 3/i),
      ).toBeInTheDocument();
    });

    expect(
      screen.queryByText(/New CharacterInfo registrations support up to 5 character parts/i),
    ).not.toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: /Replace in Client/i }),
    ).toBeEnabled();
  });

  it("installs every staged LGO file for an existing six-part replacement", async () => {
    importCommandMocks.checkModelIdAvailable.mockResolvedValue(false);
    const lgoFiles = [
      "E:/client/pko-tools/imports/character/model/character/0000030000.lgo",
      "E:/client/pko-tools/imports/character/model/character/0000030001.lgo",
      "E:/client/pko-tools/imports/character/model/character/0000031001.lgo",
      "E:/client/pko-tools/imports/character/model/character/0000031002.lgo",
      "E:/client/pko-tools/imports/character/model/character/0000031003.lgo",
      "E:/client/pko-tools/imports/character/model/character/0000031004.lgo",
    ];
    const textureFiles = [
      "E:/client/pko-tools/imports/character/texture/0000030000.bmp",
      "E:/client/pko-tools/imports/character/texture/0000031001.bmp",
    ];

    renderResultStep("3", {
      lgo_files: lgoFiles,
      texture_files: textureFiles,
      mesh_count: 6,
    });

    await waitFor(() => {
      expect(
        screen.getByRole("button", { name: /Replace in Client/i }),
      ).toBeEnabled();
    });

    fireEvent.click(screen.getByRole("button", { name: /Replace in Client/i }));

    await waitFor(() => {
      expect(importCommandMocks.installImportedCharacterFiles).toHaveBeenCalledWith(
        "project-1",
        "E:/client/pko-tools/imports/character/animation/0000.lab",
        lgoFiles,
        textureFiles,
        true,
      );
    });
  });

  it("waits for the model ID lookup before installing character files", async () => {
    let resolveAvailability!: (available: boolean) => void;
    importCommandMocks.checkModelIdAvailable.mockReturnValue(
      new Promise<boolean>((resolve) => {
        resolveAvailability = resolve;
      }),
    );

    renderResultStep("900");

    await waitFor(() => {
      expect(importCommandMocks.checkModelIdAvailable).toHaveBeenCalledWith(
        "project-1",
        900,
      );
    });

    const installButton = screen.getByRole("button", {
      name: /Install in Client/i,
    });
    expect(installButton).toBeDisabled();

    fireEvent.click(installButton);
    expect(importCommandMocks.installImportedCharacterFiles).not.toHaveBeenCalled();

    resolveAvailability(true);

    await waitFor(() => {
      expect(installButton).toBeEnabled();
    });
  });

  it("previews every staged LGO file for an existing six-part replacement", async () => {
    importCommandMocks.checkModelIdAvailable.mockResolvedValue(false);
    importCommandMocks.loadCharacterImportPreview.mockResolvedValue("{}");
    const lgoFiles = [
      "E:/client/pko-tools/imports/character/model/character/0000030000.lgo",
      "E:/client/pko-tools/imports/character/model/character/0000030001.lgo",
      "E:/client/pko-tools/imports/character/model/character/0000031001.lgo",
      "E:/client/pko-tools/imports/character/model/character/0000031002.lgo",
      "E:/client/pko-tools/imports/character/model/character/0000031003.lgo",
      "E:/client/pko-tools/imports/character/model/character/0000031004.lgo",
    ];

    renderResultStep("3", {
      lgo_files: lgoFiles,
      mesh_count: 6,
    });

    fireEvent.click(screen.getByRole("button", { name: /View Model/i }));

    await waitFor(() => {
      expect(importCommandMocks.loadCharacterImportPreview).toHaveBeenCalledWith(
        "E:/client/pko-tools/imports/character/animation/0000.lab",
        lgoFiles,
      );
    });
  });

  it("previews character imports from lgo_files when the legacy lgo_file field is empty", async () => {
    importCommandMocks.loadCharacterImportPreview.mockResolvedValue("{}");
    const lgoFiles = [
      "E:/client/pko-tools/imports/character/model/character/0000030000.lgo",
      "E:/client/pko-tools/imports/character/model/character/0000030001.lgo",
    ];

    renderResultStep("3", {
      lgo_file: "",
      lgo_files: lgoFiles,
      mesh_count: 2,
    });

    fireEvent.click(screen.getByRole("button", { name: /View Model/i }));

    await waitFor(() => {
      expect(importCommandMocks.loadCharacterImportPreview).toHaveBeenCalledWith(
        "E:/client/pko-tools/imports/character/animation/0000.lab",
        lgoFiles,
      );
    });
  });

  it("keeps new six-part character imports out of CharacterInfo registration", async () => {
    importCommandMocks.checkImportedCharacterClientCompatibility.mockResolvedValue({
      model_id: 901,
      compatible: false,
      character_id: null,
      character_name: null,
      animation_file: null,
      lgo_files: [],
      texture_files: [],
      errors: ["CharacterInfo.txt has no row for model ID 901"],
      warnings: [],
    });

    renderResultStep("901", {
      lgo_files: [
        "E:/client/pko-tools/imports/character/model/character/0009010000.lgo",
        "E:/client/pko-tools/imports/character/model/character/0009010001.lgo",
        "E:/client/pko-tools/imports/character/model/character/0009011001.lgo",
        "E:/client/pko-tools/imports/character/model/character/0009011002.lgo",
        "E:/client/pko-tools/imports/character/model/character/0009011003.lgo",
        "E:/client/pko-tools/imports/character/model/character/0009011004.lgo",
      ],
      mesh_count: 6,
    });

    await waitFor(() => {
      expect(importCommandMocks.checkModelIdAvailable).toHaveBeenCalledWith(
        "project-1",
        901,
      );
    });

    fireEvent.click(screen.getByRole("button", { name: /Install in Client/i }));

    await waitFor(() => {
      expect(screen.getByText("Installed")).toBeInTheDocument();
    });

    expect(
      screen.getByText(
        /New CharacterInfo registrations support up to 5 character parts/i,
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: /Register in CharacterInfo\.txt/i }),
    ).toBeDisabled();
    expect(importCommandMocks.registerImportedCharacter).not.toHaveBeenCalled();
  });

  it("allows registration after installing files for a new character ID", async () => {
    renderResultStep("900");

    await waitFor(() => {
      expect(importCommandMocks.checkModelIdAvailable).toHaveBeenCalledWith(
        "project-1",
        900,
      );
    });

    fireEvent.click(screen.getByRole("button", { name: /Install in Client/i }));

    await waitFor(() => {
      expect(screen.getByText("Installed")).toBeInTheDocument();
    });

    const registerButton = screen.getByRole("button", {
      name: /Register in CharacterInfo\.txt/i,
    });
    await waitFor(() => expect(registerButton).toBeEnabled());

    fireEvent.click(registerButton);

    await waitFor(() => {
      expect(importCommandMocks.registerImportedCharacter).toHaveBeenCalledWith(
        "project-1",
        900,
        "Imported Lance",
        1,
      );
    });
  });

  it("shows the client preflight result after installing character files", async () => {
    importCommandMocks.checkModelIdAvailable.mockResolvedValue(false);
    importCommandMocks.checkImportedCharacterClientCompatibility.mockResolvedValue({
      model_id: 0,
      compatible: true,
      character_id: 1,
      character_name: "Lance",
      animation_file: "0000.lab",
      lgo_files: ["0000000000.lgo"],
      texture_files: ["0000000000.bmp"],
      errors: [],
      warnings: [],
    });

    renderResultStep("0");

    await waitFor(() => {
      expect(screen.getByRole("button", { name: /Replace in Client/i })).toBeEnabled();
    });

    fireEvent.click(screen.getByRole("button", { name: /Replace in Client/i }));

    await waitFor(() => {
      expect(
        importCommandMocks.checkImportedCharacterClientCompatibility,
      ).toHaveBeenCalledWith("project-1", 0);
    });
    expect(screen.getByText("Client preflight passed")).toBeInTheDocument();
    expect(screen.getByText(/CharacterInfo ID 1/i)).toBeInTheDocument();
  });
});
