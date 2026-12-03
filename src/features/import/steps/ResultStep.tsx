import { Button } from "@/components/ui/button";
import { useAtomValue, useSetAtom } from "jotai";
import { importWizardStateAtom, resetImportWizardAtom } from "@/store/import";
import { currentProjectAtom } from "@/store/project";
import {
  checkModelIdAvailable,
  checkImportedCharacterClientCompatibility,
  registerImportedCharacter,
  installImportedCharacterFiles,
  loadModelPreview,
  loadCharacterImportPreview,
  type CharacterClientCompatibilityReport,
} from "@/commands/import";
import { createWorkbench } from "@/commands/item";
import { toast } from "@/hooks/use-toast";
import { Check, Eye, FolderOpen, HardDriveDownload, Loader2, ShieldCheck, TriangleAlert, UserPlus, Wrench } from "lucide-react";
import { useEffect, useState } from "react";
import { useNavigate } from "react-router";
import { invokeTimed as invoke } from "@/commands/invokeTimed";
import { itemGltfJsonAtom, selectedItemAtom, itemMetadataAtom, itemLitInfoAtom } from "@/store/item";
import { characterGltfJsonAtom } from "@/store/character";
import { activeWorkbenchAtom, isWorkbenchModeAtom, workbenchListAtom } from "@/store/workbench";
import { listWorkbenches, loadWorkbench } from "@/commands/item";
import { parseImportModelId } from "../modelId";

const MAX_CLIENT_CHARACTER_PARTS = 5;

export function ResultStep() {
  const state = useAtomValue(importWizardStateAtom);
  const currentProject = useAtomValue(currentProjectAtom);
  const resetWizard = useSetAtom(resetImportWizardAtom);
  const setItemGltfJson = useSetAtom(itemGltfJsonAtom);
  const setSelectedItem = useSetAtom(selectedItemAtom);
  const setItemMetadata = useSetAtom(itemMetadataAtom);
  const setItemLitInfo = useSetAtom(itemLitInfoAtom);
  const setCharacterGltfJson = useSetAtom(characterGltfJsonAtom);
  const setActiveWorkbench = useSetAtom(activeWorkbenchAtom);
  const setIsWorkbenchMode = useSetAtom(isWorkbenchModeAtom);
  const setWorkbenchList = useSetAtom(workbenchListAtom);
  const navigate = useNavigate();
  const [registering, setRegistering] = useState(false);
  const [registered, setRegistered] = useState(false);
  const [installing, setInstalling] = useState(false);
  const [installed, setInstalled] = useState(false);
  const [replaceExisting, setReplaceExisting] = useState(false);
  const [loadingPreview, setLoadingPreview] = useState(false);
  const [openingWorkbench, setOpeningWorkbench] = useState(false);
  const [modelIdAvailable, setModelIdAvailable] = useState<boolean | null>(null);
  const [checkingModelId, setCheckingModelId] = useState(false);
  const [checkingClientCompatibility, setCheckingClientCompatibility] = useState(false);
  const [clientCompatibility, setClientCompatibility] =
    useState<CharacterClientCompatibilityReport | null>(null);

  const characterModelId =
    state.importType === "character"
      ? parseImportModelId(state.modelId, "character")
      : null;

  useEffect(() => {
    if (
      state.importType !== "character" ||
      !currentProject?.id ||
      characterModelId === null
    ) {
      setModelIdAvailable(null);
      setCheckingModelId(false);
      return;
    }

    let cancelled = false;
    setCheckingModelId(true);

    checkModelIdAvailable(currentProject.id, characterModelId)
      .then((available) => {
        if (cancelled) return;
        setModelIdAvailable(available);
        if (!available) {
          setReplaceExisting(true);
        }
      })
      .catch(() => {
        if (cancelled) return;
        setModelIdAvailable(null);
      })
      .finally(() => {
        if (!cancelled) {
          setCheckingModelId(false);
        }
      });

    return () => {
      cancelled = true;
    };
  }, [state.importType, currentProject?.id, characterModelId]);

  const result = state.result;
  if (!result) return null;
  const lgoFiles = result.lgo_files?.length
    ? result.lgo_files
    : result.lgo_file
      ? [result.lgo_file]
      : [];
  const characterMeshCount = result.mesh_count || lgoFiles.length || 0;
  const existingCharacterRegistration =
    state.importType === "character" && modelIdAvailable === false;
  const showNewCharacterPartLimit =
    state.importType === "character" &&
    modelIdAvailable !== false &&
    characterMeshCount > MAX_CLIENT_CHARACTER_PARTS;
  const canRegisterCharacter =
    installed &&
    modelIdAvailable === true &&
    characterMeshCount > 0 &&
    characterMeshCount <= MAX_CLIENT_CHARACTER_PARTS;
  const canInstallCharacterFiles =
    state.importType === "character" &&
    !!currentProject?.id &&
    !!result.lab_file &&
    lgoFiles.length > 0 &&
    characterModelId !== null &&
    modelIdAvailable !== null &&
    !checkingModelId;

  async function openFolder() {
    try {
      const dir = result?.import_dir || result?.lgo_file;
      if (dir) {
        await invoke("plugin:opener|reveal_item_in_dir", { path: dir });
      }
    } catch {
      // Fallback - not critical
    }
  }

  async function installCharacterFiles() {
    if (!currentProject?.id || !result?.lab_file || lgoFiles.length === 0) return;

    setInstalling(true);
    try {
      const installResult = await installImportedCharacterFiles(
        currentProject.id,
        result.lab_file,
        lgoFiles,
        result.texture_files,
        replaceExisting
      );
      setInstalled(true);
      toast({
        title: "Installed in client",
        description: `${installResult.installed_count} file${installResult.installed_count === 1 ? "" : "s"} ${replaceExisting ? "replaced in" : "copied into"} the client asset folders.`,
      });
      await checkClientCompatibility(false);
    } catch (err) {
      toast({
        title: "Install failed",
        description: String(err),
      });
    } finally {
      setInstalling(false);
    }
  }

  async function checkClientCompatibility(showToast = true) {
    if (!currentProject?.id || characterModelId === null) return null;

    setCheckingClientCompatibility(true);
    try {
      const report = await checkImportedCharacterClientCompatibility(
        currentProject.id,
        characterModelId
      );
      setClientCompatibility(report);
      if (showToast) {
        toast({
          title: report.compatible ? "Client preflight passed" : "Client preflight needs attention",
          description: report.compatible
            ? "CharacterInfo, LAB, LGO, and referenced textures resolve and decode through the client lookup path."
            : report.errors[0] || "One or more client-load checks failed.",
        });
      }
      return report;
    } catch (err) {
      setClientCompatibility(null);
      toast({
        title: "Client preflight failed",
        description: String(err),
      });
      return null;
    } finally {
      setCheckingClientCompatibility(false);
    }
  }

  async function registerCharacter() {
    if (
      !currentProject?.id ||
      characterModelId === null ||
      !result ||
      !canRegisterCharacter
    ) {
      return;
    }

    setRegistering(true);
    try {
      const name = state.characterName || `Imported_${state.modelId}`;
      const meshCount = characterMeshCount || 1;
      const res = await registerImportedCharacter(
        currentProject.id,
        characterModelId,
        name,
        meshCount
      );
      setRegistered(true);
      toast({
        title: "Registered",
        description: `Character registered with ID ${res.character_id}`,
      });
      await checkClientCompatibility(false);
    } catch (err) {
      toast({
        title: "Registration failed",
        description: String(err),
      });
    } finally {
      setRegistering(false);
    }
  }

  async function openInWorkbench() {
    if (!result?.lgo_file || !currentProject?.id || !state.modelId) return;

    setOpeningWorkbench(true);
    try {
      // Create workbench entry
      await createWorkbench(
        currentProject.id,
        state.modelId,
        state.characterName || `Imported_${state.modelId}`,
        0,
        state.filePath || null,
        state.scaleFactor || 1.0,
        result.lgo_file
      );

      // Load the workbench state and glTF preview
      const wbState = await loadWorkbench(currentProject.id, state.modelId);
      const gltfJson = await loadModelPreview(result.lgo_file, wbState.hasGlowOverlay);

      // Refresh workbench list
      const wbList = await listWorkbenches(currentProject.id);
      setWorkbenchList(wbList);

      // Switch to workbench mode
      setSelectedItem(null);
      setItemMetadata(null);
      setItemLitInfo(null);
      setItemGltfJson(gltfJson);
      setActiveWorkbench(wbState);
      setIsWorkbenchMode(true);
      resetWizard();
      navigate("/items");
    } catch (err) {
      toast({
        title: "Failed to open workbench",
        description: String(err),
      });
    } finally {
      setOpeningWorkbench(false);
    }
  }

  async function viewModel() {
    if (!result) return;
    if (state.importType === "item" && !result.lgo_file) return;

    setLoadingPreview(true);
    try {
      if (state.importType === "item") {
        const gltfJson = await loadModelPreview(result.lgo_file);
        setSelectedItem(null);
        setItemMetadata(null);
        setItemLitInfo(null);
        setItemGltfJson(gltfJson);
        resetWizard();
        navigate("/items");
      } else {
        if (!result.lab_file || lgoFiles.length === 0) {
          throw new Error("Imported character preview is missing LAB or LGO files");
        }
        const gltfJson = await loadCharacterImportPreview(result.lab_file, lgoFiles);
        setCharacterGltfJson(gltfJson);
        resetWizard();
        navigate("/characters");
      }
    } catch (err) {
      toast({
        title: "Preview failed",
        description: String(err),
      });
    } finally {
      setLoadingPreview(false);
    }
  }

  return (
    <div className="space-y-4">
      <div className="flex items-center gap-2 text-green-400">
        <Check className="h-5 w-5" />
        <span className="font-medium">Import complete</span>
      </div>

      <div className="space-y-2 text-sm">
        <p className="text-muted-foreground">Files created:</p>
        {result.lab_file && (
          <div className="p-2 rounded bg-muted/50 text-xs font-mono break-all">
            {result.lab_file}
          </div>
        )}
        {lgoFiles.map((file) => (
          <div
            key={file}
            className="p-2 rounded bg-muted/50 text-xs font-mono break-all"
          >
            {file}
          </div>
        ))}
        {result.texture_files.length > 0 && (
          <div className="space-y-1">
            {result.texture_files.map((f, i) => (
              <div
                key={i}
                className="p-1.5 rounded bg-muted/30 text-xs font-mono break-all"
              >
                {f}
              </div>
            ))}
          </div>
        )}
      </div>

      <div className="flex gap-2 flex-wrap">
        <Button
          variant="outline"
          size="sm"
          onClick={viewModel}
          disabled={loadingPreview}
        >
          {loadingPreview ? (
            <Loader2 className="h-4 w-4 mr-1 animate-spin" />
          ) : (
            <Eye className="h-4 w-4 mr-1" />
          )}
          {loadingPreview ? "Loading..." : "View Model"}
        </Button>

        {state.importType === "item" && (
          <Button
            variant="outline"
            size="sm"
            onClick={openInWorkbench}
            disabled={openingWorkbench}
          >
            {openingWorkbench ? (
              <Loader2 className="h-4 w-4 mr-1 animate-spin" />
            ) : (
              <Wrench className="h-4 w-4 mr-1" />
            )}
            {openingWorkbench ? "Opening..." : "Open in Workbench"}
          </Button>
        )}

        {result.import_dir && (
          <Button variant="outline" size="sm" onClick={openFolder}>
            <FolderOpen className="h-4 w-4 mr-1" />
            Open Folder
          </Button>
        )}

        {state.importType === "character" && !installed && (
          <Button
            variant="outline"
            size="sm"
            onClick={installCharacterFiles}
            disabled={installing || !canInstallCharacterFiles}
          >
            {installing ? (
              <Loader2 className="h-4 w-4 mr-1 animate-spin" />
            ) : (
              <HardDriveDownload className="h-4 w-4 mr-1" />
            )}
            {installing ? "Installing..." : replaceExisting ? "Replace in Client" : "Install in Client"}
          </Button>
        )}

        {state.importType === "character" && installed && (
          <span className="text-xs text-green-400 flex items-center gap-1">
            <Check className="h-3 w-3" /> Installed
          </span>
        )}

        {state.importType === "character" && installed && (
          <Button
            variant="outline"
            size="sm"
            onClick={() => checkClientCompatibility(true)}
            disabled={checkingClientCompatibility}
          >
            {checkingClientCompatibility ? (
              <Loader2 className="h-4 w-4 mr-1 animate-spin" />
            ) : (
              <ShieldCheck className="h-4 w-4 mr-1" />
            )}
            {checkingClientCompatibility ? "Checking..." : "Recheck Client Files"}
          </Button>
        )}

        {state.importType === "character" && !registered && !existingCharacterRegistration && (
          <Button
            variant="outline"
            size="sm"
            onClick={registerCharacter}
            disabled={registering || checkingModelId || !canRegisterCharacter}
          >
            <UserPlus className="h-4 w-4 mr-1" />
            {registering ? "Registering..." : "Register in CharacterInfo.txt"}
          </Button>
        )}

        {registered && (
          <span className="text-xs text-green-400 flex items-center gap-1">
            <Check className="h-3 w-3" /> Registered
          </span>
        )}
      </div>

      {existingCharacterRegistration && (
        <p className="flex items-start gap-2 rounded border border-amber-400/30 bg-amber-500/10 px-3 py-2 text-xs text-amber-200">
          <TriangleAlert className="mt-0.5 h-3.5 w-3.5 shrink-0 text-amber-400" />
          <span>
            CharacterInfo.txt already has model ID {characterModelId}. Install replaces staged LAB, LGO, and texture files; registration is only for new IDs.
          </span>
        </p>
      )}

      {state.importType === "character" && clientCompatibility && (
        <div
          className={`rounded border px-3 py-2 text-xs ${
            clientCompatibility.compatible
              ? "border-green-400/30 bg-green-500/10 text-green-200"
              : "border-amber-400/30 bg-amber-500/10 text-amber-200"
          }`}
        >
          <div className="flex items-center gap-2 font-medium">
            {clientCompatibility.compatible ? (
              <Check className="h-3.5 w-3.5 text-green-400" />
            ) : (
              <TriangleAlert className="h-3.5 w-3.5 text-amber-400" />
            )}
            {clientCompatibility.compatible
              ? "Client preflight passed"
              : "Client preflight needs attention"}
          </div>
          <p className="mt-1 text-muted-foreground">
            {clientCompatibility.character_id
              ? `CharacterInfo ID ${clientCompatibility.character_id}`
              : "CharacterInfo row missing"}
            ; {clientCompatibility.lgo_files.length} LGO file
            {clientCompatibility.lgo_files.length === 1 ? "" : "s"};{" "}
            {clientCompatibility.texture_files.length} texture
            {clientCompatibility.texture_files.length === 1 ? "" : "s"} decoded.
          </p>
          {clientCompatibility.errors.slice(0, 3).map((error) => (
            <p key={error} className="mt-1">
              {error}
            </p>
          ))}
          {clientCompatibility.warnings.slice(0, 2).map((warning) => (
            <p key={warning} className="mt-1 text-muted-foreground">
              {warning}
            </p>
          ))}
        </div>
      )}

      {state.importType === "character" && !installed && (
        <label className="flex items-start gap-2 rounded border bg-muted/30 px-3 py-2 text-xs">
          <input
            type="checkbox"
            checked={replaceExisting}
            onChange={(event) => setReplaceExisting(event.target.checked)}
            className="mt-0.5 h-3.5 w-3.5"
          />
          <span className="min-w-0">
            <span className="flex items-center gap-1 font-medium">
              <TriangleAlert className="h-3.5 w-3.5 text-amber-400" />
              Replace existing client files
            </span>
            <span className="mt-0.5 block text-muted-foreground">
              Use this when re-importing an edited roundtrip over the same LAB, LGO, or texture names.
            </span>
          </span>
        </label>
      )}

      {showNewCharacterPartLimit && (
        <p className="text-xs text-amber-400">
          New CharacterInfo registrations support up to {MAX_CLIENT_CHARACTER_PARTS} character parts.
        </p>
      )}

      <Button variant="ghost" size="sm" onClick={resetWizard}>
        Import Another
      </Button>
    </div>
  );
}
