import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { useAtomValue, useSetAtom } from "jotai";
import {
  importWizardStateAtom,
  setImportModelIdAtom,
  setImportCharacterNameAtom,
  setImportScaleAtom,
} from "@/store/import";
import { currentProjectAtom } from "@/store/project";
import { useEffect, useRef, useState } from "react";
import { checkModelIdAvailable, getNextAvailableModelId } from "@/commands/import";
import { Loader2, Check, TriangleAlert, X } from "lucide-react";
import {
  MAX_IMPORT_MODEL_ID,
  minimumModelIdForImport,
  parseImportModelId,
} from "../modelId";

export function ConfigurationStep() {
  const state = useAtomValue(importWizardStateAtom);
  const setModelId = useSetAtom(setImportModelIdAtom);
  const setCharName = useSetAtom(setImportCharacterNameAtom);
  const setScale = useSetAtom(setImportScaleAtom);
  const currentProject = useAtomValue(currentProjectAtom);

  const [idAvailable, setIdAvailable] = useState<boolean | null>(null);
  const [checking, setChecking] = useState(false);
  const debounceRef = useRef<ReturnType<typeof setTimeout>>();
  const minModelId = minimumModelIdForImport(state.importType);
  const existingCharacterId = state.importType === "character" && idAvailable === false;
  const suggestedPkoModelId =
    state.importType === "character"
      ? state.meshAnalysis?.pko_suggested_model_id
      : null;
  const usingPkoSuggestedId =
    typeof suggestedPkoModelId === "number" &&
    state.modelId === suggestedPkoModelId.toString();
  const showScaleControl = state.importType === "item";

  // Prefer the source PKO model ID when importing an exported PKO character.
  useEffect(() => {
    if (state.modelId !== "") return;

    if (typeof suggestedPkoModelId === "number") {
      setModelId(suggestedPkoModelId.toString());
      return;
    }

    if (currentProject?.id) {
      getNextAvailableModelId(currentProject.id)
        .then((nextId) => {
          setModelId(nextId.toString());
        })
        .catch(() => {});
    }
  }, [currentProject?.id, setModelId, state.modelId, suggestedPkoModelId]);

  // Debounced availability check
  useEffect(() => {
    if (!currentProject?.id || !state.modelId) {
      setIdAvailable(null);
      return;
    }

    const modelIdNum = parseImportModelId(state.modelId, state.importType);
    if (modelIdNum === null) {
      setIdAvailable(null);
      return;
    }

    setChecking(true);
    clearTimeout(debounceRef.current);

    debounceRef.current = setTimeout(() => {
      checkModelIdAvailable(currentProject.id, modelIdNum)
        .then((available) => {
          setIdAvailable(available);
          setChecking(false);
        })
        .catch(() => {
          setIdAvailable(null);
          setChecking(false);
        });
    }, 500);

    return () => clearTimeout(debounceRef.current);
  }, [state.modelId, state.importType, currentProject?.id]);

  return (
    <div className="space-y-4">
      <div>
        <Label className="text-sm font-medium">Model ID</Label>
        <div className="flex items-center gap-2 mt-1">
          <Input
            type="number"
            min={minModelId}
            max={MAX_IMPORT_MODEL_ID}
            value={state.modelId}
            onChange={(e) => setModelId(e.target.value)}
            placeholder={state.importType === "character" ? "e.g. 0-3 or 800" : "e.g. 800"}
            className="w-32"
          />
          {checking && <Loader2 className="h-4 w-4 animate-spin text-muted-foreground" />}
          {!checking && idAvailable === true && (
            <span className="flex items-center gap-1 text-green-400 text-xs">
              <Check className="h-3 w-3" /> Available
            </span>
          )}
          {!checking && existingCharacterId && (
            <span className="flex items-center gap-1 text-amber-400 text-xs">
              <TriangleAlert className="h-3 w-3" /> Existing ID
            </span>
          )}
          {!checking && idAvailable === false && !existingCharacterId && (
            <span className="flex items-center gap-1 text-red-400 text-xs">
              <X className="h-3 w-3" /> Already in use
            </span>
          )}
        </div>
        <p className="text-xs text-muted-foreground mt-1">
          {existingCharacterId
            ? "Existing character IDs update staged LAB, LGO, and texture files; registration is only for new IDs."
            : usingPkoSuggestedId
              ? "PKO metadata suggested this model ID from the source part names."
            : `Framework Number used in CharacterInfo.txt${state.importType === "character" ? "; main-character replacements use 0-3" : ""}`}
        </p>
      </div>

      {state.importType === "character" && (
        <div>
          <Label className="text-sm font-medium">Character Name</Label>
          <Input
            value={state.characterName}
            onChange={(e) => setCharName(e.target.value)}
            placeholder="e.g. Custom Warrior"
            className="mt-1"
          />
          <p className="text-xs text-muted-foreground mt-1">
            Display name in CharacterInfo.txt (optional for registration)
          </p>
        </div>
      )}

      {showScaleControl && (
        <div>
          <Label className="text-sm font-medium">Scale Factor</Label>
          <div className="flex items-center gap-3 mt-1">
            <Input
              type="number"
              step={0.01}
              min={0.001}
              value={state.scaleFactor}
              onChange={(e) => setScale(parseFloat(e.target.value) || 1.0)}
              className="w-28"
            />
            <span className="text-xs text-muted-foreground">
              PKO height ~2.0 units
            </span>
          </div>
        </div>
      )}
    </div>
  );
}
