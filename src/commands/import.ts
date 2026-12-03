import { invokeTimed as invoke } from "@/commands/invokeTimed";
import type {
  MeshAnalysisReport,
  ValidationReport,
  ScaleAnalysis,
  AnalyzedModelReport,
  BoneMapping,
  ManualMappingOverride,
  MappingValidation,
} from "@/types/import";

export const analyzeMesh = async (
  filePath: string
): Promise<MeshAnalysisReport> => {
  return invoke("analyze_mesh", { filePath });
};

export const analyzeMeshScale = async (
  filePath: string
): Promise<ScaleAnalysis> => {
  return invoke("analyze_mesh_scale", { filePath });
};

export const validateModelForImport = async (
  filePath: string,
  importType: "character" | "item"
): Promise<ValidationReport> => {
  return invoke("validate_model_for_import", { filePath, importType });
};

export const checkModelIdAvailable = async (
  projectId: string,
  modelId: number
): Promise<boolean> => {
  return invoke("check_model_id_available", { projectId, modelId });
};

export const getNextAvailableModelId = async (
  projectId: string
): Promise<number> => {
  return invoke("get_next_available_model_id", { projectId });
};

export const registerImportedCharacter = async (
  projectId: string,
  modelId: number,
  name: string,
  meshCount = 1
): Promise<{ character_id: number }> => {
  return invoke("register_imported_character", {
    projectId,
    modelId,
    name,
    meshCount,
  });
};

export type CharacterImportResult = {
  lab_file: string;
  lgo_file: string;
  lgo_files: string[];
  texture_files: string[];
  import_dir: string;
  mesh_count: number;
};

export type CharacterInstallResult = {
  installed_files: string[];
  installed_count: number;
};

export type CharacterClientCompatibilityReport = {
  model_id: number;
  compatible: boolean;
  character_id: number | null;
  character_name: string | null;
  animation_file: string | null;
  lgo_files: string[];
  texture_files: string[];
  errors: string[];
  warnings: string[];
};

export const importCharacterFromGltf = async (
  modelId: number,
  filePath: string
): Promise<CharacterImportResult> => {
  return invoke("import_character_from_gltf", { modelId, filePath });
};

export const installImportedCharacterFiles = async (
  projectId: string,
  labFile: string,
  lgoFiles: string[],
  textureFiles: string[],
  overwrite = false
): Promise<CharacterInstallResult> => {
  return invoke("install_imported_character_files", {
    projectId,
    labFile,
    lgoFiles,
    textureFiles,
    overwrite,
  });
};

export const checkImportedCharacterClientCompatibility = async (
  projectId: string,
  modelId: number
): Promise<CharacterClientCompatibilityReport> => {
  return invoke("check_imported_character_client_compatibility", {
    projectId,
    modelId,
  });
};

export const loadCharacterImportPreview = async (
  labFile: string,
  lgoFiles: string[]
): Promise<string> => {
  return invoke("load_character_import_preview", { labFile, lgoFiles });
};

// Retarget commands

export const analyzeExternalModel = async (
  filePath: string
): Promise<AnalyzedModelReport> => {
  return invoke("analyze_external_model", { filePath });
};

export const autoMapBones = async (
  filePath: string
): Promise<BoneMapping> => {
  return invoke("auto_map_bones_cmd", { filePath });
};

export const applyBoneMapping = async (
  filePath: string,
  overrides: ManualMappingOverride[]
): Promise<BoneMapping> => {
  return invoke("apply_bone_mapping", { filePath, overrides });
};

export const validateBoneMapping = async (
  filePath: string,
  overrides: ManualMappingOverride[]
): Promise<MappingValidation> => {
  return invoke("validate_bone_mapping", { filePath, overrides });
};

export const loadModelPreview = async (
  lgoPath: string,
  hasOverlay?: boolean
): Promise<string> => {
  return invoke("load_model_preview", { lgoPath, hasOverlay: hasOverlay ?? false });
};

export const previewTextureConversion = async (
  filePath: string
): Promise<{
  original_width: number;
  original_height: number;
  final_width: number;
  final_height: number;
  alpha_stripped: boolean;
  was_resized: boolean;
}> => {
  return invoke("preview_texture_conversion", { filePath });
};
