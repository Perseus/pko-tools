use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::{Cursor, Write},
    path::{Path, PathBuf},
    str::FromStr,
};

use gltf::import;
use tauri::{AppHandle, Emitter};

use crate::{
    animation::character::LW_INVALID_INDEX,
    broadcast::get_broadcaster,
    client_paths,
    d3d::D3DPrimitiveType,
    text_encoding,
    validation::limits::{LW_MAX_SUBSET_NUM, LW_MAX_TEXTURESTAGE_NUM},
    AppState,
};

use super::{
    get_character_gltf_json, get_character_gltf_json_with_options, get_character_metadata,
    info::{get_all_characters, parse_character_table},
    mesh::{
        D3DFVF_DIFFUSE, D3DFVF_LASTBETA_UBYTE4, D3DFVF_NORMAL, D3DFVF_TEX1, D3DFVF_TEX2,
        D3DFVF_TEXCOUNT_MASK, D3DFVF_TEXCOUNT_SHIFT, D3DFVF_XYZ, D3DFVF_XYZB1, D3DFVF_XYZB2,
        D3DFVF_XYZB3, D3DFVF_XYZB4, D3DFVF_XYZRHW,
    },
    model::CharacterGeometricModel,
    texture::TextureType,
    Character, CharacterMetadata,
};

const MAX_CLIENT_CHARACTER_PARTS: usize = 5;
const MAX_CLIENT_INDEX_VALUE: u32 = u16::MAX as u32;
const MAX_CLIENT_BONE_DUMMIES: u32 = 64;
const MAX_CLIENT_VERTEX_BLEND_BONE_PALETTE: usize = 50;
const FVF_XYZNORMAL: u32 = D3DFVF_XYZ | D3DFVF_NORMAL;
const FVF_XYZRHWDIFFUSETEX1: u32 = D3DFVF_XYZRHW | D3DFVF_DIFFUSE | D3DFVF_TEX1;
const FVF_XYZRHWDIFFUSETEX2: u32 = D3DFVF_XYZRHW | D3DFVF_DIFFUSE | D3DFVF_TEX2;
const FVF_XYZDIFFUSE: u32 = D3DFVF_XYZ | D3DFVF_DIFFUSE;
const FVF_XYZDIFFUSETEX1: u32 = D3DFVF_XYZ | D3DFVF_DIFFUSE | D3DFVF_TEX1;
const FVF_XYZDIFFUSETEX2: u32 = D3DFVF_XYZ | D3DFVF_DIFFUSE | D3DFVF_TEX2;
const FVF_XYZNORMALTEX1: u32 = D3DFVF_XYZ | D3DFVF_NORMAL | D3DFVF_TEX1;
const FVF_XYZNORMALTEX2: u32 = D3DFVF_XYZ | D3DFVF_NORMAL | D3DFVF_TEX2;
const FVF_XYZNORMALDIFFUSETEX1: u32 = D3DFVF_XYZ | D3DFVF_NORMAL | D3DFVF_DIFFUSE | D3DFVF_TEX1;
const FVF_XYZNORMALDIFFUSETEX2: u32 = D3DFVF_XYZ | D3DFVF_NORMAL | D3DFVF_DIFFUSE | D3DFVF_TEX2;
const FVF_XYZB1DIFFUSETEX1: u32 = D3DFVF_XYZB1 | D3DFVF_DIFFUSE | D3DFVF_TEX1;
const FVF_XYZB1DIFFUSETEX2: u32 = D3DFVF_XYZB1 | D3DFVF_DIFFUSE | D3DFVF_TEX2;
const FVF_XYZUBYTE4NORMALTEX1: u32 =
    D3DFVF_XYZ | D3DFVF_LASTBETA_UBYTE4 | D3DFVF_NORMAL | D3DFVF_TEX1;
const FVF_XYZB2UBYTE4NORMALTEX1: u32 =
    D3DFVF_XYZB2 | D3DFVF_LASTBETA_UBYTE4 | D3DFVF_NORMAL | D3DFVF_TEX1;
const FVF_XYZB3UBYTE4NORMALTEX1: u32 =
    D3DFVF_XYZB3 | D3DFVF_LASTBETA_UBYTE4 | D3DFVF_NORMAL | D3DFVF_TEX1;
const FVF_XYZB4UBYTE4NORMALTEX1: u32 =
    D3DFVF_XYZB4 | D3DFVF_LASTBETA_UBYTE4 | D3DFVF_NORMAL | D3DFVF_TEX1;
const FVF_XYZUBYTE4NORMALTEX2: u32 =
    D3DFVF_XYZ | D3DFVF_LASTBETA_UBYTE4 | D3DFVF_NORMAL | D3DFVF_TEX2;
const FVF_XYZB2UBYTE4NORMALTEX2: u32 =
    D3DFVF_XYZB2 | D3DFVF_LASTBETA_UBYTE4 | D3DFVF_NORMAL | D3DFVF_TEX2;
const FVF_XYZB3UBYTE4NORMALTEX2: u32 =
    D3DFVF_XYZB3 | D3DFVF_LASTBETA_UBYTE4 | D3DFVF_NORMAL | D3DFVF_TEX2;
const FVF_XYZB4UBYTE4NORMALTEX2: u32 =
    D3DFVF_XYZB4 | D3DFVF_LASTBETA_UBYTE4 | D3DFVF_NORMAL | D3DFVF_TEX2;

#[derive(serde::Serialize)]
pub struct CharacterAction {
    pub action_id: u16,
    pub name: String,
    pub start_frame: u32,
    pub end_frame: u32,
    pub key_frames: Vec<u32>,
    pub weapon_mode: Option<String>,
}

#[tauri::command]
pub async fn get_character_list(project_id: String) -> Result<Vec<Character>, String> {
    if let Ok(proj_id) = uuid::Uuid::from_str(&project_id) {
        match get_all_characters(proj_id) {
            Ok(characters) => Ok(characters),
            Err(e) => Err(e.to_string()),
        }
    } else {
        Err("Invalid project id".to_string())
    }
}

#[tauri::command]
pub async fn load_character(
    app: AppHandle,
    app_state: tauri::State<'_, AppState>,
    project_id: String,
    character_id: u32,
) -> Result<String, String> {
    let project_id = uuid::Uuid::from_str(&project_id).map_err(|e| e.to_string())?;

    // Check cache first
    {
        let cache = app_state
            .character_gltf_cache
            .lock()
            .map_err(|e| e.to_string())?;
        if let Some(cached) = cache.get(&(project_id, character_id)) {
            return Ok(cached.clone());
        }
    }

    let mut receiver = get_broadcaster().subscribe();

    tauri::async_runtime::spawn(async move {
        while let Ok(message) = receiver.recv().await {
            app.emit("load_character_update", message)
                .unwrap_or_else(|e| eprintln!("Error emitting load_character_update: {}", e));
        }
    });

    let char_gltf_json =
        get_character_gltf_json(project_id, character_id).map_err(|e| e.to_string())?;

    // Store in cache
    {
        let mut cache = app_state
            .character_gltf_cache
            .lock()
            .map_err(|e| e.to_string())?;
        cache.insert((project_id, character_id), char_gltf_json.clone());
    }

    Ok(char_gltf_json)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportResult {
    pub file_path: String,
    pub folder_path: String,
    pub coordinate_space: String,
    pub mesh_count: usize,
    pub model_parts: Vec<String>,
}

#[tauri::command]
pub async fn export_to_gltf(
    app: AppHandle,
    app_state: tauri::State<'_, AppState>,
    character_id: u32,
    y_up: Option<bool>,
) -> Result<ExportResult, String> {
    let y_up = y_up.unwrap_or(false);
    let current_project = app_state.preferences.get_current_project();
    if current_project.is_none() {
        return Err("No project selected".to_string());
    }

    let project_id = current_project.unwrap();
    let project_uuid =
        uuid::Uuid::from_str(&project_id).map_err(|_| "Invalid project id".to_string())?;

    // Get the project to access its directory
    let project = crate::projects::project::Project::get_project(project_uuid)
        .map_err(|e| format!("Failed to get project: {}", e))?;

    // Create exports directory in the game client folder
    let exports_dir = project
        .project_directory
        .join("pko-tools")
        .join("exports")
        .join("gltf");
    std::fs::create_dir_all(&exports_dir)
        .map_err(|e| format!("Failed to create exports directory: {}", e))?;

    let mut receiver = get_broadcaster().subscribe();

    tauri::async_runtime::spawn(async move {
        while let Ok(message) = receiver.recv().await {
            app.emit("export_to_gltf_update", message)
                .unwrap_or_else(|e| eprintln!("Error emitting export_to_gltf_update: {}", e));
        }
    });

    let character = get_character_gltf_json_with_options(project_uuid, character_id, y_up);
    if character.is_err() {
        return Err(character.err().unwrap().to_string());
    }

    let gltf_json = character.unwrap();
    let metadata = get_character_metadata(project_uuid, character_id).map_err(|e| e.to_string())?;
    let file_path = exports_dir.join(format!("{}.gltf", character_id));
    let mut file =
        File::create(&file_path).map_err(|e| format!("Failed to create export file: {}", e))?;
    file.write_all(gltf_json.as_bytes())
        .map_err(|e| format!("Failed to write export file: {}", e))?;

    Ok(ExportResult {
        file_path: file_path.to_string_lossy().to_string(),
        folder_path: exports_dir.to_string_lossy().to_string(),
        coordinate_space: if y_up {
            "standard_y_up".to_string()
        } else {
            "pko_native".to_string()
        },
        mesh_count: metadata.model_parts.len(),
        model_parts: metadata.model_parts,
    })
}

#[tauri::command]
pub async fn import_character_from_gltf(
    app: AppHandle,
    app_state: tauri::State<'_, AppState>,
    model_id: u32,
    file_path: String,
) -> Result<CharacterImportResult, String> {
    let current_project = app_state.preferences.get_current_project();
    if current_project.is_none() {
        return Err("No project selected".to_string());
    }

    let project_id = current_project.unwrap();
    let project_uuid =
        uuid::Uuid::from_str(&project_id).map_err(|_| "Invalid project id".to_string())?;
    let project = crate::projects::project::Project::get_project(project_uuid)
        .map_err(|e| format!("Failed to get project: {}", e))?;

    let mut receiver = get_broadcaster().subscribe();

    tauri::async_runtime::spawn(async move {
        while let Ok(message) = receiver.recv().await {
            app.emit("import_character_from_gltf_update", message)
                .unwrap_or_else(|e| {
                    eprintln!("Error emitting import_character_from_gltf_update: {}", e)
                });
        }
    });

    let gltf_path = PathBuf::from(&file_path);
    if !gltf_path.exists() {
        return Err(format!("File not found: {}", file_path));
    }

    let gltf_data = import(&gltf_path).map_err(|e| format!("Failed to import glTF data: {}", e))?;

    let (gltf, buffers, images) = gltf_data;
    let import_dir = project
        .project_directory
        .join("pko-tools")
        .join("imports")
        .join("character");

    let result =
        Character::import_gltf_with_char_id_to_dir(gltf, buffers, images, model_id, &import_dir)
            .map_err(|e| format!("Something failed while parsing the glTF file: {}", e))?;

    {
        let mut cache = app_state
            .character_gltf_cache
            .lock()
            .map_err(|e| e.to_string())?;
        cache.remove(&(project_uuid, model_id));
    }

    let lgo_files: Vec<String> = result
        .mesh_files
        .iter()
        .map(|path| path.to_string_lossy().to_string())
        .collect();
    let lgo_file = lgo_files.first().cloned().unwrap_or_default();

    Ok(CharacterImportResult {
        lab_file: result.animation_file.to_string_lossy().to_string(),
        lgo_file,
        lgo_files,
        texture_files: result
            .texture_files
            .iter()
            .map(|path| path.to_string_lossy().to_string())
            .collect(),
        import_dir: result.import_dir.to_string_lossy().to_string(),
        mesh_count: result.mesh_count,
    })
}

#[derive(serde::Serialize)]
pub struct CharacterImportResult {
    pub lab_file: String,
    pub lgo_file: String,
    pub lgo_files: Vec<String>,
    pub texture_files: Vec<String>,
    pub import_dir: String,
    pub mesh_count: usize,
}

#[derive(Debug, serde::Serialize)]
pub struct CharacterInstallResult {
    pub installed_files: Vec<String>,
    pub installed_count: usize,
}

#[derive(Debug, serde::Serialize)]
pub struct CharacterClientCompatibilityReport {
    pub model_id: u32,
    pub compatible: bool,
    pub character_id: Option<u32>,
    pub character_name: Option<String>,
    pub animation_file: Option<String>,
    pub lgo_files: Vec<String>,
    pub texture_files: Vec<String>,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

#[tauri::command]
pub async fn check_imported_character_client_compatibility(
    project_id: String,
    model_id: u32,
) -> Result<CharacterClientCompatibilityReport, String> {
    let project_id =
        uuid::Uuid::from_str(&project_id).map_err(|_| "Invalid project id".to_string())?;
    let project = crate::projects::project::Project::get_project(project_id)
        .map_err(|e| format!("Failed to get project: {}", e))?;

    check_installed_character_client_compatibility(project.project_directory.as_ref(), model_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn install_imported_character_files(
    project_id: String,
    lab_file: String,
    lgo_files: Vec<String>,
    texture_files: Vec<String>,
    overwrite: Option<bool>,
) -> Result<CharacterInstallResult, String> {
    let project_id =
        uuid::Uuid::from_str(&project_id).map_err(|_| "Invalid project id".to_string())?;
    let project = crate::projects::project::Project::get_project(project_id)
        .map_err(|e| format!("Failed to get project: {}", e))?;
    let staging_root = project
        .project_directory
        .join("pko-tools")
        .join("imports")
        .join("character");

    let lgo_paths = lgo_files.into_iter().map(PathBuf::from).collect::<Vec<_>>();
    let texture_paths = texture_files
        .into_iter()
        .map(PathBuf::from)
        .collect::<Vec<_>>();

    install_imported_character_files_to_client(
        project.project_directory.as_ref(),
        &staging_root,
        Path::new(&lab_file),
        &lgo_paths,
        &texture_paths,
        overwrite.unwrap_or(false),
    )
    .map_err(|e| e.to_string())
}

struct CharacterInstallPlanEntry {
    source: PathBuf,
    target: PathBuf,
}

fn install_imported_character_files_to_client(
    project_dir: &Path,
    staging_root: &Path,
    lab_file: &Path,
    lgo_files: &[PathBuf],
    texture_files: &[PathBuf],
    overwrite: bool,
) -> anyhow::Result<CharacterInstallResult> {
    if lgo_files.is_empty() {
        anyhow::bail!("At least one LGO file is required to install a character");
    }

    let staging_root = fs::canonicalize(staging_root).map_err(|error| {
        anyhow::anyhow!(
            "Failed to resolve character import staging directory {}: {}",
            staging_root.display(),
            error
        )
    })?;

    let mut plan = Vec::new();
    push_character_install_plan_entry(
        &mut plan,
        &staging_root,
        lab_file,
        client_paths::asset_file(
            project_dir,
            "animation",
            Path::new(required_file_name(lab_file, "LAB file")?),
        ),
    )?;

    for lgo_file in lgo_files {
        push_character_install_plan_entry(
            &mut plan,
            &staging_root,
            lgo_file,
            client_paths::asset_file(
                project_dir,
                "model",
                Path::new("character").join(Path::new(required_file_name(lgo_file, "LGO file")?)),
            ),
        )?;
    }

    for texture_file in texture_files {
        push_character_install_plan_entry(
            &mut plan,
            &staging_root,
            texture_file,
            client_paths::asset_file(
                project_dir,
                "texture",
                Path::new("character")
                    .join(Path::new(required_file_name(texture_file, "texture file")?)),
            ),
        )?;
    }

    for entry in &plan {
        if let Ok(target) = fs::canonicalize(&entry.target) {
            if target == entry.source {
                continue;
            }
            if !overwrite {
                anyhow::bail!(
                    "Target file already exists: {}. Remove it or enable overwrite.",
                    entry.target.display()
                );
            }
        } else if entry.target.exists() && !overwrite {
            anyhow::bail!(
                "Target file already exists: {}. Remove it or enable overwrite.",
                entry.target.display()
            );
        }
    }

    let mut installed_files = Vec::with_capacity(plan.len());
    for entry in plan {
        if let Some(parent) = entry.target.parent() {
            fs::create_dir_all(parent)?;
        }
        if fs::canonicalize(&entry.target)
            .ok()
            .is_some_and(|target| target == entry.source)
        {
            installed_files.push(entry.target.to_string_lossy().to_string());
            continue;
        }
        fs::copy(&entry.source, &entry.target)?;
        installed_files.push(entry.target.to_string_lossy().to_string());
    }

    Ok(CharacterInstallResult {
        installed_count: installed_files.len(),
        installed_files,
    })
}

fn check_installed_character_client_compatibility(
    project_dir: &Path,
    model_id: u32,
) -> anyhow::Result<CharacterClientCompatibilityReport> {
    let mut report = CharacterClientCompatibilityReport {
        model_id,
        compatible: false,
        character_id: None,
        character_name: None,
        animation_file: None,
        lgo_files: Vec::new(),
        texture_files: Vec::new(),
        errors: Vec::new(),
        warnings: Vec::new(),
    };

    let characters = parse_character_table(project_dir)?;
    let Some(character) = characters
        .into_iter()
        .find(|character| character.model as u32 == model_id)
    else {
        report.errors.push(format!(
            "CharacterInfo.txt has no row for model ID {model_id}"
        ));
        return Ok(report);
    };

    report.character_id = Some(character.id);
    report.character_name = Some(character.name.clone());

    let animation_path = character.animation_file_path(project_dir);
    let animation_file_name = asset_file_name(&animation_path);
    report.animation_file = Some(animation_file_name.clone());
    let mut animation_bone_count = None;
    if !animation_path.exists() {
        report.errors.push(format!(
            "Animation file is missing: animation/{animation_file_name}"
        ));
    } else {
        match crate::animation::character::LwBoneFile::from_file(animation_path.clone()) {
            Ok(animation) => {
                validate_character_animation_skeleton(
                    &animation_file_name,
                    &animation,
                    &mut report.errors,
                );
                animation_bone_count = Some(animation.base_seq.len());
            }
            Err(error) => {
                report.errors.push(format!(
                    "Animation file failed to parse: animation/{animation_file_name}: {error}"
                ));
            }
        }
    }

    let model_parts = character.resolve_model_parts(project_dir);
    if model_parts.is_empty() {
        report.errors.push(format!(
            "Model ID {model_id} resolved no client-loadable LGO files"
        ));
    }
    if model_parts.len() > MAX_CLIENT_CHARACTER_PARTS {
        report.errors.push(format!(
            "Model ID {model_id} resolves {} LGO files, but this PKO client loads at most {MAX_CLIENT_CHARACTER_PARTS}",
            model_parts.len()
        ));
    }

    let mut texture_files = BTreeSet::new();
    for (_model_file_id, lgo_path) in model_parts {
        let lgo_file_name = asset_file_name(&lgo_path);
        report.lgo_files.push(lgo_file_name.clone());

        if !lgo_path.exists() {
            report.errors.push(format!(
                "Model file is missing: model/character/{lgo_file_name}"
            ));
            continue;
        }

        match CharacterGeometricModel::from_file(lgo_path.clone()) {
            Ok(model) => {
                validate_character_mesh_structure(
                    &lgo_file_name,
                    &model,
                    &mut report.errors,
                    &mut report.warnings,
                );
                if let Some(bone_count) = animation_bone_count {
                    validate_character_mesh_skinning(
                        &lgo_file_name,
                        &model,
                        bone_count,
                        &mut report.errors,
                        &mut report.warnings,
                    );
                }
                collect_character_texture_files(
                    project_dir,
                    &lgo_file_name,
                    &model,
                    &mut texture_files,
                    &mut report.errors,
                    &mut report.warnings,
                );
            }
            Err(error) => report.errors.push(format!(
                "Model file failed to parse: model/character/{lgo_file_name}: {error}"
            )),
        }
    }

    report.texture_files = texture_files.into_iter().collect();
    report.compatible = report.errors.is_empty();
    Ok(report)
}

fn validate_character_animation_skeleton(
    animation_file_name: &str,
    animation: &crate::animation::character::LwBoneFile,
    errors: &mut Vec<String>,
) {
    let bone_count = animation.base_seq.len();
    if animation.header.bone_num as usize != bone_count {
        errors.push(format!(
            "{animation_file_name} bone header count is {}, but the parsed sequence has {bone_count} entries",
            animation.header.bone_num
        ));
    }
    if animation.invmat_seq.len() != bone_count {
        errors.push(format!(
            "{animation_file_name} has {} inverse bind matrices for {bone_count} bones",
            animation.invmat_seq.len()
        ));
    }
    if animation.key_seq.len() != bone_count {
        errors.push(format!(
            "{animation_file_name} has {} animation key records for {bone_count} bones",
            animation.key_seq.len()
        ));
    }
    if animation.header.dummy_num as usize != animation.dummy_seq.len() {
        errors.push(format!(
            "{animation_file_name} dummy header count is {}, but the parsed sequence has {} entries",
            animation.header.dummy_num,
            animation.dummy_seq.len()
        ));
    }
    if animation.dummy_seq.len() > MAX_CLIENT_BONE_DUMMIES as usize {
        errors.push(format!(
            "{animation_file_name} has {} dummies, which exceeds PKO client bone dummy limit {MAX_CLIENT_BONE_DUMMIES}",
            animation.dummy_seq.len()
        ));
    }

    for (bone_index, bone) in animation.base_seq.iter().enumerate() {
        if bone.parent_id == LW_INVALID_INDEX {
            continue;
        }

        let parent_index = bone.parent_id as usize;
        if parent_index >= bone_count {
            errors.push(format!(
                "{animation_file_name} bone {bone_index} parent_id {} is outside animation bone range 0..{bone_count}",
                bone.parent_id
            ));
        } else if parent_index >= bone_index {
            errors.push(format!(
                "{animation_file_name} bone {bone_index} parent_id {} is not earlier than the child bone; PKO builds runtime bone matrices in sequence",
                bone.parent_id
            ));
        }
    }

    for (dummy_index, dummy) in animation.dummy_seq.iter().enumerate() {
        if dummy.id >= MAX_CLIENT_BONE_DUMMIES {
            errors.push(format!(
                "{animation_file_name} dummy {dummy_index} id {} is outside PKO client bone dummy range 0..{}",
                dummy.id,
                MAX_CLIENT_BONE_DUMMIES - 1
            ));
        }

        if dummy.parent_bone_id == LW_INVALID_INDEX {
            continue;
        }

        if dummy.parent_bone_id as usize >= bone_count {
            errors.push(format!(
                "{animation_file_name} dummy {dummy_index} parent_bone_id {} is outside animation bone range 0..{bone_count}",
                dummy.parent_bone_id
            ));
        }
    }
}

fn validate_character_mesh_structure(
    lgo_file_name: &str,
    model: &CharacterGeometricModel,
    errors: &mut Vec<String>,
    warnings: &mut Vec<String>,
) {
    let Some(mesh) = model.mesh_info.as_ref() else {
        warnings.push(format!(
            "Model file has no mesh data: model/character/{lgo_file_name}"
        ));
        return;
    };

    let vertex_count = mesh.vertex_seq.len();
    validate_sequence_count(
        lgo_file_name,
        "vertex",
        mesh.header.vertex_num,
        vertex_count,
        errors,
    );
    validate_sequence_count(
        lgo_file_name,
        "index",
        mesh.header.index_num,
        mesh.index_seq.len(),
        errors,
    );
    validate_sequence_count(
        lgo_file_name,
        "subset",
        mesh.header.subset_num,
        mesh.subset_seq.len(),
        errors,
    );
    if mesh.subset_seq.len() > LW_MAX_SUBSET_NUM as usize {
        errors.push(format!(
            "{lgo_file_name} has {} mesh subsets, which exceeds PKO client subset/material limit {LW_MAX_SUBSET_NUM}",
            mesh.subset_seq.len()
        ));
    }
    validate_sequence_count(
        lgo_file_name,
        "vertex element",
        mesh.header.vertex_element_num,
        mesh.vertex_element_seq.len(),
        errors,
    );

    if mesh.header.pt_type == D3DPrimitiveType::TriangleList && mesh.index_seq.len() % 3 != 0 {
        errors.push(format!(
            "{lgo_file_name} triangle-list index count {} is not divisible by 3",
            mesh.index_seq.len()
        ));
    }

    if !is_client_supported_mesh_fvf(mesh.header.fvf) {
        errors.push(format!(
            "{lgo_file_name} has unsupported FVF 0x{:x}; PKO client character rendering only supports the fixed FVF cases handled by _ConvertMeshDataVB",
            mesh.header.fvf
        ));
    }
    if client_mesh_fvf_uses_blend(mesh.header.fvf) {
        if mesh.blend_seq.len() != vertex_count {
            errors.push(format!(
                "{lgo_file_name} FVF 0x{:x} requires vertex blend records for {vertex_count} vertices, but the parsed mesh has {} blend records; PKO client rendering reads blend_seq for this FVF",
                mesh.header.fvf,
                mesh.blend_seq.len()
            ));
        }
        if mesh.bone_index_seq.is_empty() {
            errors.push(format!(
                "{lgo_file_name} FVF 0x{:x} requires a non-empty bone index palette; PKO client modern LGO loading only allocates blend data when bone_index_num is non-zero",
                mesh.header.fvf
            ));
        }
    }

    for (index, &vertex_index) in mesh.index_seq.iter().enumerate() {
        if vertex_index > MAX_CLIENT_INDEX_VALUE {
            errors.push(format!(
                "{lgo_file_name} index_seq[{index}] references vertex {vertex_index}, which exceeds PKO client 16-bit index buffer range 0..{MAX_CLIENT_INDEX_VALUE}"
            ));
        }
        if vertex_index as usize >= vertex_count {
            errors.push(format!(
                "{lgo_file_name} index_seq[{index}] references vertex {vertex_index}, but the mesh has {vertex_count} vertices"
            ));
        }
    }

    let fvf_texcoord_count =
        ((mesh.header.fvf & D3DFVF_TEXCOUNT_MASK) >> D3DFVF_TEXCOUNT_SHIFT) as usize;
    if fvf_texcoord_count > mesh.texcoord_seq.len() {
        errors.push(format!(
            "{lgo_file_name} FVF declares {fvf_texcoord_count} texture coordinate sets, but PKO character meshes support {}",
            mesh.texcoord_seq.len()
        ));
    }
    for (set_index, texcoords) in mesh.texcoord_seq.iter().enumerate() {
        if set_index < fvf_texcoord_count.min(mesh.texcoord_seq.len()) {
            if texcoords.len() != vertex_count {
                errors.push(format!(
                    "{lgo_file_name} TEXCOORD_{set_index} has {} entries for {vertex_count} vertices",
                    texcoords.len()
                ));
            }
        } else if !texcoords.is_empty() {
            errors.push(format!(
                "{lgo_file_name} has TEXCOORD_{set_index} data, but the FVF declares only {fvf_texcoord_count} texture coordinate sets"
            ));
        }
    }

    if mesh.header.fvf & D3DFVF_NORMAL != 0 {
        if mesh.normal_seq.len() != vertex_count {
            errors.push(format!(
                "{lgo_file_name} normal sequence has {} entries for {vertex_count} vertices",
                mesh.normal_seq.len()
            ));
        }
    } else if !mesh.normal_seq.is_empty() {
        errors.push(format!(
            "{lgo_file_name} has normal data, but the FVF does not declare normals"
        ));
    }

    if mesh.header.fvf & D3DFVF_DIFFUSE != 0 {
        if mesh.vercol_seq.len() != vertex_count {
            errors.push(format!(
                "{lgo_file_name} vertex color sequence has {} entries for {vertex_count} vertices",
                mesh.vercol_seq.len()
            ));
        }
    } else if !mesh.vercol_seq.is_empty() {
        errors.push(format!(
            "{lgo_file_name} has vertex color data, but the FVF does not declare diffuse colors"
        ));
    }

    validate_character_mesh_subset_ranges(lgo_file_name, vertex_count, mesh, errors, warnings);
    validate_character_mesh_materials(lgo_file_name, model, mesh.subset_seq.len(), errors);
}

fn is_client_supported_mesh_fvf(fvf: u32) -> bool {
    matches!(
        fvf,
        FVF_XYZNORMAL
            | FVF_XYZRHWDIFFUSETEX1
            | FVF_XYZRHWDIFFUSETEX2
            | FVF_XYZDIFFUSE
            | FVF_XYZDIFFUSETEX1
            | FVF_XYZDIFFUSETEX2
            | FVF_XYZNORMALTEX1
            | FVF_XYZNORMALTEX2
            | FVF_XYZNORMALDIFFUSETEX1
            | FVF_XYZNORMALDIFFUSETEX2
            | FVF_XYZB1DIFFUSETEX1
            | FVF_XYZB1DIFFUSETEX2
            | FVF_XYZUBYTE4NORMALTEX1
            | FVF_XYZB2UBYTE4NORMALTEX1
            | FVF_XYZB3UBYTE4NORMALTEX1
            | FVF_XYZB4UBYTE4NORMALTEX1
            | FVF_XYZUBYTE4NORMALTEX2
            | FVF_XYZB2UBYTE4NORMALTEX2
            | FVF_XYZB3UBYTE4NORMALTEX2
            | FVF_XYZB4UBYTE4NORMALTEX2
    )
}

fn client_mesh_fvf_uses_blend(fvf: u32) -> bool {
    matches!(
        fvf,
        FVF_XYZB1DIFFUSETEX1
            | FVF_XYZB1DIFFUSETEX2
            | FVF_XYZUBYTE4NORMALTEX1
            | FVF_XYZB2UBYTE4NORMALTEX1
            | FVF_XYZB3UBYTE4NORMALTEX1
            | FVF_XYZB4UBYTE4NORMALTEX1
            | FVF_XYZUBYTE4NORMALTEX2
            | FVF_XYZB2UBYTE4NORMALTEX2
            | FVF_XYZB3UBYTE4NORMALTEX2
            | FVF_XYZB4UBYTE4NORMALTEX2
    )
}

fn validate_sequence_count(
    lgo_file_name: &str,
    label: &str,
    header_count: u32,
    parsed_count: usize,
    errors: &mut Vec<String>,
) {
    if header_count as usize != parsed_count {
        errors.push(format!(
            "{lgo_file_name} {label} header count is {header_count}, but the parsed sequence has {parsed_count} entries"
        ));
    }
}

fn validate_character_mesh_materials(
    lgo_file_name: &str,
    model: &CharacterGeometricModel,
    subset_count: usize,
    errors: &mut Vec<String>,
) {
    if model.header.mtl_size == 0 {
        if subset_count > 0 {
            errors.push(format!(
                "{lgo_file_name} has {subset_count} mesh subsets but no material section"
            ));
        }
        return;
    }

    let Some(materials) = model.material_seq.as_ref() else {
        errors.push(format!(
            "{lgo_file_name} material section is present but no materials were parsed"
        ));
        return;
    };

    if model.material_num as usize != materials.len() {
        errors.push(format!(
            "{lgo_file_name} material header count is {}, but the parsed sequence has {} entries",
            model.material_num,
            materials.len()
        ));
    }
    if model.material_num > LW_MAX_SUBSET_NUM || materials.len() > LW_MAX_SUBSET_NUM as usize {
        errors.push(format!(
            "{lgo_file_name} has {} materials ({} parsed), which exceeds PKO client subset/material limit {LW_MAX_SUBSET_NUM}",
            model.material_num,
            materials.len()
        ));
    }

    if subset_count > 0 && materials.len() != subset_count {
        errors.push(format!(
            "{lgo_file_name} has {subset_count} mesh subsets but {} materials; PKO renders subsets by material index",
            materials.len()
        ));
    }
}

fn validate_character_mesh_subset_ranges(
    lgo_file_name: &str,
    vertex_count: usize,
    mesh: &crate::character::mesh::CharacterMeshInfo,
    errors: &mut Vec<String>,
    warnings: &mut Vec<String>,
) {
    for (subset_index, subset) in mesh.subset_seq.iter().enumerate() {
        if subset.primitive_num == 0 {
            warnings.push(format!(
                "{lgo_file_name} subset {subset_index} has no primitives"
            ));
        }

        let start_index = subset.start_index as usize;
        let index_span = (subset.primitive_num as usize).saturating_mul(3);
        let Some(end_index) = start_index.checked_add(index_span) else {
            errors.push(format!(
                "{lgo_file_name} subset {subset_index} index range overflows"
            ));
            continue;
        };
        if end_index > mesh.index_seq.len() {
            errors.push(format!(
                "{lgo_file_name} subset {subset_index} index range {start_index}..{end_index} exceeds {} indices",
                mesh.index_seq.len()
            ));
        }

        let min_index = subset.min_index as usize;
        let subset_vertex_count = subset.vertex_num as usize;
        let Some(max_vertex_exclusive) = min_index.checked_add(subset_vertex_count) else {
            errors.push(format!(
                "{lgo_file_name} subset {subset_index} vertex range overflows"
            ));
            continue;
        };
        let declared_vertex_range_is_valid =
            min_index < vertex_count && max_vertex_exclusive <= vertex_count;
        if !declared_vertex_range_is_valid {
            errors.push(format!(
                "{lgo_file_name} subset {subset_index} vertex range {min_index}..{max_vertex_exclusive} exceeds {vertex_count} vertices"
            ));
        }

        if end_index <= mesh.index_seq.len() && declared_vertex_range_is_valid {
            for (offset, &vertex_index) in mesh.index_seq[start_index..end_index].iter().enumerate()
            {
                let vertex_index = vertex_index as usize;
                if vertex_index < min_index || vertex_index >= max_vertex_exclusive {
                    let index_seq_index = start_index + offset;
                    errors.push(format!(
                        "{lgo_file_name} subset {subset_index} index_seq[{index_seq_index}] references vertex {vertex_index} outside declared subset vertex range {min_index}..{max_vertex_exclusive}"
                    ));
                }
            }
        }
    }
}

fn validate_character_mesh_skinning(
    lgo_file_name: &str,
    model: &CharacterGeometricModel,
    animation_bone_count: usize,
    errors: &mut Vec<String>,
    warnings: &mut Vec<String>,
) {
    let Some(mesh) = model.mesh_info.as_ref() else {
        warnings.push(format!(
            "Model file has no mesh skinning data: model/character/{lgo_file_name}"
        ));
        return;
    };

    if mesh.header.bone_index_num as usize != mesh.bone_index_seq.len() {
        errors.push(format!(
            "{lgo_file_name} bone index header count is {}, but the parsed sequence has {} entries",
            mesh.header.bone_index_num,
            mesh.bone_index_seq.len()
        ));
    }
    if mesh.bone_index_seq.len() > MAX_CLIENT_VERTEX_BLEND_BONE_PALETTE {
        errors.push(format!(
            "{lgo_file_name} has {} bone palette entries, which exceeds the PKO client vertex-blend shader buffer limit {MAX_CLIENT_VERTEX_BLEND_BONE_PALETTE}",
            mesh.bone_index_seq.len()
        ));
    }

    for (index, &lab_bone_index) in mesh.bone_index_seq.iter().enumerate() {
        if lab_bone_index as usize >= animation_bone_count {
            errors.push(format!(
                "{lgo_file_name} bone_index_seq[{index}] references LAB bone {lab_bone_index}, but the animation has {animation_bone_count} bones"
            ));
        }
    }

    if mesh.blend_seq.is_empty() {
        return;
    }

    if mesh.blend_seq.len() != mesh.vertex_seq.len() {
        errors.push(format!(
            "{lgo_file_name} has {} vertex blend records for {} vertices",
            mesh.blend_seq.len(),
            mesh.vertex_seq.len()
        ));
    }

    if mesh.bone_index_seq.is_empty() {
        errors.push(format!(
            "{lgo_file_name} has vertex blend records but no bone index palette"
        ));
        return;
    }

    for (vertex_index, blend) in mesh.blend_seq.iter().enumerate() {
        let indices = blend.indexd.to_le_bytes();
        for (influence_index, (&palette_index, &weight)) in
            indices.iter().zip(blend.weight.iter()).enumerate()
        {
            if weight == 0.0 {
                continue;
            }
            if palette_index as usize >= mesh.bone_index_seq.len() {
                errors.push(format!(
                    "{lgo_file_name} vertex {vertex_index} influence {influence_index} references bone palette index {palette_index}, but the palette has {} entries",
                    mesh.bone_index_seq.len()
                ));
            }
        }
    }
}

fn collect_character_texture_files(
    project_dir: &Path,
    lgo_file_name: &str,
    model: &CharacterGeometricModel,
    texture_files: &mut BTreeSet<String>,
    errors: &mut Vec<String>,
    warnings: &mut Vec<String>,
) {
    let Some(materials) = model.material_seq.as_ref() else {
        warnings.push(format!(
            "Model file has no material texture sequence: model/character/{lgo_file_name}"
        ));
        return;
    };

    let mut referenced_textures = 0usize;
    for (material_index, material) in materials.iter().enumerate() {
        let mut saw_invalid_stage = false;
        for (texture_index, texture) in material.tex_seq.iter().enumerate() {
            if texture.stage == LW_INVALID_INDEX {
                if texture._type == TextureType::File {
                    errors.push(format!(
                        "{lgo_file_name} material {material_index} texture slot {texture_index} is a file texture but has invalid texture stage; PKO stops loading texture slots at LW_INVALID_INDEX"
                    ));
                }
                saw_invalid_stage = true;
                continue;
            }

            if texture._type != TextureType::File {
                continue;
            }

            if saw_invalid_stage {
                errors.push(format!(
                    "{lgo_file_name} material {material_index} texture slot {texture_index} is a file texture after an invalid texture stage; PKO stops loading texture slots at the first LW_INVALID_INDEX"
                ));
                continue;
            }

            if texture.stage >= LW_MAX_TEXTURESTAGE_NUM {
                errors.push(format!(
                    "{lgo_file_name} material {material_index} texture slot {texture_index} uses texture stage {}, which is outside PKO client texture stage range 0..{}",
                    texture.stage,
                    LW_MAX_TEXTURESTAGE_NUM - 1
                ));
                continue;
            }

            if texture.stage as usize != texture_index {
                errors.push(format!(
                    "{lgo_file_name} material {material_index} texture slot {texture_index} texture stage {} does not match texture slot {texture_index}; PKO character loading requires contiguous stage-to-slot mapping",
                    texture.stage
                ));
                continue;
            }

            let Some(texture_file_name) = fixed_cstr(&texture.file_name) else {
                warnings.push(format!(
                    "{lgo_file_name} material {material_index} texture slot {texture_index} has an empty file texture name"
                ));
                continue;
            };
            referenced_textures += 1;
            texture_files.insert(texture_file_name.clone());

            let texture_path = client_paths::asset_file(
                project_dir,
                "texture",
                Path::new("character").join(&texture_file_name),
            );
            if !texture_path.exists() {
                errors.push(format!(
                    "{lgo_file_name} references missing texture: texture/character/{texture_file_name}"
                ));
            } else if let Err(error) = validate_client_texture_file(&texture_path) {
                errors.push(format!(
                    "{lgo_file_name} references texture that failed to decode as a client-loadable texture: texture/character/{texture_file_name}: {error}"
                ));
            }
        }
    }

    if referenced_textures == 0 {
        warnings.push(format!(
            "Model file references no file textures: model/character/{lgo_file_name}"
        ));
    }
}

fn validate_client_texture_file(texture_path: &Path) -> anyhow::Result<()> {
    let raw = fs::read(texture_path)?;
    if raw.is_empty() {
        anyhow::bail!("file is empty");
    }

    let decoded = crate::item::model::decode_pko_texture(&raw);
    if is_dds_texture(&decoded) {
        validate_dds_texture(&decoded)?;
        return Ok(());
    }

    let decode_result = texture_path
        .extension()
        .and_then(|extension| extension.to_str())
        .and_then(image::ImageFormat::from_extension)
        .map(|format| {
            image::ImageReader::with_format(Cursor::new(decoded.as_slice()), format).decode()
        })
        .unwrap_or_else(|| image::load_from_memory(&decoded));

    decode_result
        .map(|_| ())
        .map_err(|error| anyhow::anyhow!("{error}"))
}

fn is_dds_texture(bytes: &[u8]) -> bool {
    bytes.len() >= 4 && &bytes[0..4] == b"DDS "
}

fn validate_dds_texture(bytes: &[u8]) -> anyhow::Result<()> {
    if bytes.len() < 128 {
        anyhow::bail!("DDS header is truncated");
    }

    let header_size = u32::from_le_bytes(bytes[4..8].try_into()?);
    let height = u32::from_le_bytes(bytes[12..16].try_into()?);
    let width = u32::from_le_bytes(bytes[16..20].try_into()?);
    let pixel_format_size = u32::from_le_bytes(bytes[76..80].try_into()?);

    if header_size != 124 {
        anyhow::bail!("DDS header size is {header_size}, expected 124");
    }
    if width == 0 || height == 0 {
        anyhow::bail!("DDS dimensions are invalid: {width}x{height}");
    }
    if pixel_format_size != 32 {
        anyhow::bail!("DDS pixel format size is {pixel_format_size}, expected 32");
    }

    Ok(())
}

fn fixed_cstr<const N: usize>(bytes: &[u8; N]) -> Option<String> {
    let value = text_encoding::decode_gbk_cstr(bytes);
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

fn asset_file_name(path: &Path) -> String {
    path.file_name()
        .and_then(|file_name| file_name.to_str())
        .map(str::to_string)
        .unwrap_or_else(|| path.to_string_lossy().to_string())
}

fn push_character_install_plan_entry(
    plan: &mut Vec<CharacterInstallPlanEntry>,
    staging_root: &Path,
    source: &Path,
    target: PathBuf,
) -> anyhow::Result<()> {
    let source = fs::canonicalize(source).map_err(|error| {
        anyhow::anyhow!(
            "Failed to resolve source file {}: {}",
            source.display(),
            error
        )
    })?;
    if !source.starts_with(staging_root) {
        anyhow::bail!(
            "Refusing to install file outside character import staging directory: {}",
            source.display()
        );
    }
    if !source.is_file() {
        anyhow::bail!("Source path is not a file: {}", source.display());
    }

    plan.push(CharacterInstallPlanEntry { source, target });
    Ok(())
}

fn required_file_name<'a>(path: &'a Path, label: &str) -> anyhow::Result<&'a std::ffi::OsStr> {
    path.file_name()
        .ok_or_else(|| anyhow::anyhow!("{label} is missing a file name: {}", path.display()))
}

#[tauri::command]
pub async fn load_character_import_preview(
    lab_file: String,
    lgo_files: Vec<String>,
) -> Result<String, String> {
    if lgo_files.is_empty() {
        return Err("At least one LGO file is required for preview".to_string());
    }

    let lab_path = PathBuf::from(&lab_file);
    let lgo_paths: Vec<PathBuf> = lgo_files.iter().map(PathBuf::from).collect();
    let import_dir = infer_character_import_root_from_lgo(&lgo_paths[0]);
    let ct = crate::math::coord_transform::CoordTransform::new();

    super::build_character_gltf_json_from_files(&lab_path, &lgo_paths, &import_dir, Some(&ct))
        .map_err(|e| e.to_string())
}

fn infer_character_import_root_from_lgo(lgo_path: &Path) -> PathBuf {
    let model_dir = lgo_path.parent().unwrap_or_else(|| Path::new("."));

    if model_dir
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case("character"))
        && model_dir
            .parent()
            .and_then(|path| path.file_name())
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.eq_ignore_ascii_case("model"))
    {
        return model_dir
            .parent()
            .and_then(|path| path.parent())
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();
    }

    model_dir
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf()
}

#[tauri::command]
pub async fn invalidate_character_cache(
    app_state: tauri::State<'_, AppState>,
    project_id: Option<String>,
    character_id: Option<u32>,
) -> Result<(), String> {
    let mut cache = app_state
        .character_gltf_cache
        .lock()
        .map_err(|e| e.to_string())?;

    match (project_id, character_id) {
        (Some(pid), Some(cid)) => {
            let uuid = uuid::Uuid::from_str(&pid).map_err(|e| e.to_string())?;
            cache.remove(&(uuid, cid));
        }
        _ => {
            cache.clear();
        }
    }

    Ok(())
}

#[tauri::command]
pub async fn get_character_actions(
    app_state: tauri::State<'_, AppState>,
    project_id: String,
    char_type_id: u16,
) -> Result<Vec<CharacterAction>, String> {
    let project_id =
        uuid::Uuid::from_str(&project_id).map_err(|_| "Invalid project id".to_string())?;
    let project =
        crate::projects::project::Project::get_project(project_id).map_err(|e| e.to_string())?;
    let project_dir = project.project_directory.as_ref();
    let character = super::info::get_character(project_id, char_type_id as u32).ok();

    let action_table_path = client_paths::script_txt_file(project_dir, "CharacterAction.tx");
    let action_info_path = client_paths::table_file(project_dir, "CharacterActionInfo.bin");
    let poseinfo_path = client_paths::table_file(project_dir, "characterposeinfo.bin");

    let (action_table, lookup_id) = if action_table_path.exists() {
        (
            crate::animation::action_table::load_action_table(&action_table_path),
            character.map(|c| c.action_id).unwrap_or(char_type_id),
        )
    } else {
        (
            crate::animation::action_table::load_action_info_bin(&action_info_path),
            char_type_id,
        )
    };
    let action_table = action_table.map_err(|e| e.to_string())?;
    let pose_table =
        crate::animation::pose_info::load_poseinfo(&poseinfo_path).map_err(|e| e.to_string())?;

    let actions = action_table.get(&lookup_id).cloned().unwrap_or_default();

    let result: Vec<CharacterAction> = actions
        .into_iter()
        .filter(|a| !(a.start_frame == 0 && a.end_frame == 0))
        .map(|a| {
            let (name, weapon_mode) =
                if let Some((entry, weapon_idx)) = pose_table.get_base_pose(a.action_id) {
                    let base = entry.name.clone();
                    let wm = if entry.weapon_variants.iter().filter(|&&v| v != 0).count() > 1 {
                        Some(crate::animation::pose_info::WEAPON_MODES[weapon_idx].to_string())
                    } else {
                        None
                    };
                    (base, wm)
                } else if let Some(name) = pose_table.get_pose_name(a.action_id) {
                    (name.to_string(), None)
                } else {
                    (format!("Action {}", a.action_id), None)
                };

            CharacterAction {
                action_id: a.action_id,
                name,
                start_frame: a.start_frame,
                end_frame: a.end_frame,
                key_frames: a.key_frames,
                weapon_mode,
            }
        })
        .collect();

    Ok(result)
}

#[tauri::command]
pub async fn get_character_metadata_cmd(
    project_id: String,
    character_id: u32,
) -> Result<CharacterMetadata, String> {
    let project_id =
        uuid::Uuid::from_str(&project_id).map_err(|_| "Invalid project id".to_string())?;

    let metadata = get_character_metadata(project_id, character_id).map_err(|e| e.to_string())?;

    Ok(metadata)
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;
    use binrw::BinWrite;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn export_result_serializes_with_frontend_field_names() {
        let result = ExportResult {
            file_path: "C:/client/pko-tools/exports/gltf/1.gltf".to_string(),
            folder_path: "C:/client/pko-tools/exports/gltf".to_string(),
            coordinate_space: "pko_native".to_string(),
            mesh_count: 5,
            model_parts: vec!["0000000000".to_string()],
        };

        let json = serde_json::to_value(&result).expect("serialize export result");

        assert_eq!(json["filePath"].as_str(), Some(result.file_path.as_str()));
        assert_eq!(
            json["folderPath"].as_str(),
            Some(result.folder_path.as_str())
        );
        assert_eq!(
            json["coordinateSpace"].as_str(),
            Some(result.coordinate_space.as_str())
        );
        assert_eq!(json["meshCount"].as_u64(), Some(result.mesh_count as u64));
        assert_eq!(
            json["modelParts"][0].as_str(),
            Some(result.model_parts[0].as_str())
        );
        assert!(json.get("file_path").is_none());
        assert!(json.get("coordinate_space").is_none());
    }

    #[test]
    fn character_import_result_serializes_full_lgo_list_for_frontend() {
        let result = CharacterImportResult {
            lab_file: "C:/client/pko-tools/imports/character/animation/0003.lab".to_string(),
            lgo_file: "C:/client/pko-tools/imports/character/model/character/0000030000.lgo"
                .to_string(),
            lgo_files: vec![
                "C:/client/pko-tools/imports/character/model/character/0000030000.lgo".to_string(),
                "C:/client/pko-tools/imports/character/model/character/0000030001.lgo".to_string(),
            ],
            texture_files: vec![
                "C:/client/pko-tools/imports/character/texture/character/0000030000.bmp"
                    .to_string(),
            ],
            import_dir: "C:/client/pko-tools/imports/character".to_string(),
            mesh_count: 2,
        };

        let json = serde_json::to_value(&result).expect("serialize character import result");

        assert_eq!(json["lab_file"].as_str(), Some(result.lab_file.as_str()));
        assert_eq!(json["lgo_file"].as_str(), Some(result.lgo_file.as_str()));
        assert_eq!(json["lgo_files"].as_array().map(Vec::len), Some(2));
        assert_eq!(
            json["lgo_files"][1].as_str(),
            Some(result.lgo_files[1].as_str())
        );
        assert_eq!(json["mesh_count"].as_u64(), Some(2));
        assert!(json.get("lgoFiles").is_none());
        assert!(json.get("meshCount").is_none());
    }

    #[test]
    fn character_client_compatibility_report_serializes_frontend_fields() {
        let report = CharacterClientCompatibilityReport {
            model_id: 3,
            compatible: true,
            character_id: Some(1),
            character_name: Some("Phyllis".to_string()),
            animation_file: Some("0003.lab".to_string()),
            lgo_files: vec!["0000030000.lgo".to_string(), "0000030001.lgo".to_string()],
            texture_files: vec!["0000030000.bmp".to_string()],
            errors: Vec::new(),
            warnings: vec!["optional note".to_string()],
        };

        let json = serde_json::to_value(&report).expect("serialize compatibility report");

        assert_eq!(json["model_id"].as_u64(), Some(3));
        assert_eq!(json["compatible"].as_bool(), Some(true));
        assert_eq!(json["character_id"].as_u64(), Some(1));
        assert_eq!(json["character_name"].as_str(), Some("Phyllis"));
        assert_eq!(json["animation_file"].as_str(), Some("0003.lab"));
        assert_eq!(json["lgo_files"].as_array().map(Vec::len), Some(2));
        assert_eq!(json["texture_files"].as_array().map(Vec::len), Some(1));
        assert_eq!(json["warnings"][0].as_str(), Some("optional note"));
        assert!(json.get("modelId").is_none());
        assert!(json.get("lgoFiles").is_none());
    }

    #[test]
    fn client_texture_reference_decodes_gbk_file_names() {
        let mut bytes = [0; crate::animation::character::LW_MAX_NAME];
        bytes[..8].copy_from_slice(&[0xb2, 0xe2, 0xca, 0xd4, b'.', b'b', b'm', b'p']);

        assert_eq!(fixed_cstr(&bytes).as_deref(), Some("测试.bmp"));
    }

    fn temp_root(label: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time should be after unix epoch")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "pko_tools_character_commands_{}_{}_{}",
            label,
            std::process::id(),
            stamp
        ));
        fs::create_dir_all(&path).expect("create temp root");
        path
    }

    fn character_info_row(id: u32, model_id: u32, mesh_count: usize) -> String {
        let mut fields: Vec<String> = Vec::with_capacity(154);
        fields.push(id.to_string());
        fields.push(format!("Character_{id}"));
        fields.push(String::new());
        fields.push("4".to_string());
        fields.push("1".to_string());
        fields.push(model_id.to_string());
        fields.push("0".to_string());
        fields.push("1".to_string());
        for part_index in 0..8 {
            fields.push(if part_index < mesh_count {
                "1".to_string()
            } else {
                "0".to_string()
            });
        }
        fields.push("0,0".to_string());
        fields.push("0".to_string());
        fields.push("0".to_string());
        fields.push("0".to_string());
        fields.push("1".to_string());
        while fields.len() < 154 {
            fields.push("0".to_string());
        }
        fields.join("\t")
    }

    fn fixture_path(relative: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(relative)
    }

    fn assert_binary_files_equal(original_path: impl AsRef<Path>, new_path: impl AsRef<Path>) {
        let original_bytes =
            fs::read(original_path.as_ref()).expect("Failed to read original bytes");
        let new_bytes = fs::read(new_path.as_ref()).expect("Failed to read new bytes");

        if original_bytes == new_bytes {
            return;
        }

        let min_len = original_bytes.len().min(new_bytes.len());
        let mut first_diff = None;
        for offset in 0..min_len {
            if original_bytes[offset] != new_bytes[offset] {
                first_diff = Some((offset, original_bytes[offset], new_bytes[offset]));
                break;
            }
        }

        if let Some((offset, original, new)) = first_diff {
            panic!(
                "files should be byte-identical: {} and {}; first diff at 0x{offset:08X}: 0x{original:02X} != 0x{new:02X}",
                original_path.as_ref().display(),
                new_path.as_ref().display()
            );
        }

        panic!(
            "files should be byte-identical: {} and {}; lengths differ: {} != {}",
            original_path.as_ref().display(),
            new_path.as_ref().display(),
            original_bytes.len(),
            new_bytes.len()
        );
    }

    fn write_lgo_fixture(path: &Path, model: &CharacterGeometricModel) {
        let file = File::create(path).expect("create LGO fixture");
        let mut writer = std::io::BufWriter::new(file);
        model
            .write_options(&mut writer, binrw::Endian::Little, ())
            .expect("write LGO fixture");
    }

    fn write_lab_fixture(path: &Path, lab: &crate::animation::character::LwBoneFile) {
        let file = File::create(path).expect("create LAB fixture");
        let mut writer = std::io::BufWriter::new(file);
        lab.write_options(&mut writer, binrw::Endian::Little, ())
            .expect("write LAB fixture");
    }

    fn decode_inline_buffers(root: &gltf::json::Root) -> Vec<gltf::buffer::Data> {
        root.buffers
            .iter()
            .filter_map(|buffer| buffer.uri.as_ref())
            .filter_map(|uri| uri.strip_prefix("data:application/octet-stream;base64,"))
            .map(|base64_data| {
                gltf::buffer::Data(
                    base64::prelude::BASE64_STANDARD
                        .decode(base64_data)
                        .expect("decode embedded glTF buffer"),
                )
            })
            .collect()
    }

    fn decode_inline_images(root: &gltf::json::Root) -> Vec<gltf::image::Data> {
        root.images
            .iter()
            .filter_map(|image| image.uri.as_ref())
            .filter_map(|uri| uri.strip_prefix("data:image/png;base64,"))
            .map(|base64_data| {
                let decoded = base64::prelude::BASE64_STANDARD
                    .decode(base64_data)
                    .expect("decode embedded glTF image");
                let image = image::load_from_memory_with_format(&decoded, image::ImageFormat::Png)
                    .expect("decode embedded PNG")
                    .to_rgb8();
                let (width, height) = image.dimensions();
                gltf::image::Data {
                    pixels: image.into_raw(),
                    format: gltf::image::Format::R8G8B8,
                    width,
                    height,
                }
            })
            .collect()
    }

    #[test]
    fn infers_preview_root_from_client_compatible_character_import_layout() {
        let import_root = PathBuf::from(r"C:\client\pko-tools\imports\character");
        let lgo = import_root
            .join("model")
            .join("character")
            .join("0000000000.lgo");

        assert_eq!(infer_character_import_root_from_lgo(&lgo), import_root);
    }

    #[test]
    fn infers_preview_root_from_legacy_flat_character_import_layout() {
        let import_root = PathBuf::from(r"C:\client\pko-tools\imports\character");
        let lgo = import_root.join("model").join("0000000000.lgo");

        assert_eq!(infer_character_import_root_from_lgo(&lgo), import_root);
    }

    #[test]
    fn load_character_import_preview_uses_every_lgo_file() {
        let lab_file = fixture_path("tests/fixtures/known_good/0725.lab")
            .to_string_lossy()
            .to_string();
        let lgo_files = vec![
            fixture_path("tests/fixtures/known_good/0725000000.lgo")
                .to_string_lossy()
                .to_string(),
            fixture_path("tests/fixtures/known_good/0725000001.lgo")
                .to_string_lossy()
                .to_string(),
        ];

        let gltf_json =
            tauri::async_runtime::block_on(load_character_import_preview(lab_file, lgo_files))
                .expect("preview two-part character import");
        let gltf_root: gltf::json::Root =
            serde_json::from_str(&gltf_json).expect("deserialize preview glTF");

        assert_eq!(
            gltf_root.meshes.len(),
            2,
            "preview should include one glTF mesh for each staged LGO"
        );
    }

    #[test]
    fn installs_staged_character_files_to_client_asset_directories() {
        let project_dir = temp_root("install");
        let staging_root = project_dir
            .join("pko-tools")
            .join("imports")
            .join("character");
        let staged_animation = staging_root.join("animation");
        let staged_model = staging_root.join("model").join("character");
        let staged_texture = staging_root.join("texture").join("character");
        fs::create_dir_all(&staged_animation).expect("create staged animation dir");
        fs::create_dir_all(&staged_model).expect("create staged model dir");
        fs::create_dir_all(&staged_texture).expect("create staged texture dir");

        let lab = staged_animation.join("3001.lab");
        let lgo = staged_model.join("3001000000.lgo");
        let texture = staged_texture.join("3001000000.bmp");
        fs::write(&lab, b"lab").expect("write staged lab");
        fs::write(&lgo, b"lgo").expect("write staged lgo");
        fs::write(&texture, b"texture").expect("write staged texture");

        let result = install_imported_character_files_to_client(
            &project_dir,
            &staging_root,
            &lab,
            &[lgo.clone()],
            &[texture.clone()],
            false,
        )
        .expect("install staged character files");

        let target_lab = project_dir.join("animation").join("3001.lab");
        let target_lgo = project_dir
            .join("model")
            .join("character")
            .join("3001000000.lgo");
        let target_texture = project_dir
            .join("texture")
            .join("character")
            .join("3001000000.bmp");
        assert_eq!(fs::read(&target_lab).expect("read target lab"), b"lab");
        assert_eq!(fs::read(&target_lgo).expect("read target lgo"), b"lgo");
        assert_eq!(
            fs::read(&target_texture).expect("read target texture"),
            b"texture"
        );
        assert_eq!(result.installed_count, 3);
        assert_eq!(result.installed_files.len(), 3);

        fs::remove_dir_all(&project_dir).ok();
    }

    #[test]
    fn installs_every_staged_lgo_file_to_client_asset_directory() {
        let project_dir = temp_root("install_multi_lgo");
        let staging_root = project_dir
            .join("pko-tools")
            .join("imports")
            .join("character");
        let staged_animation = staging_root.join("animation");
        let staged_model = staging_root.join("model").join("character");
        fs::create_dir_all(&staged_animation).expect("create staged animation dir");
        fs::create_dir_all(&staged_model).expect("create staged model dir");

        let lab = staged_animation.join("0003.lab");
        let lgo_files = vec![
            staged_model.join("0000030000.lgo"),
            staged_model.join("0000030001.lgo"),
        ];
        fs::write(&lab, b"lab").expect("write staged lab");
        fs::write(&lgo_files[0], b"part 0").expect("write first staged lgo");
        fs::write(&lgo_files[1], b"part 1").expect("write second staged lgo");

        let result = install_imported_character_files_to_client(
            &project_dir,
            &staging_root,
            &lab,
            &lgo_files,
            &[],
            false,
        )
        .expect("install staged multi-LGO character files");

        let target_model = project_dir.join("model").join("character");
        assert_eq!(
            fs::read(target_model.join("0000030000.lgo")).expect("read first target lgo"),
            b"part 0"
        );
        assert_eq!(
            fs::read(target_model.join("0000030001.lgo")).expect("read second target lgo"),
            b"part 1"
        );
        assert_eq!(result.installed_count, 3);
        assert_eq!(result.installed_files.len(), 3);

        fs::remove_dir_all(&project_dir).ok();
    }

    #[test]
    fn install_refuses_files_outside_character_import_staging() {
        let project_dir = temp_root("outside_staging");
        let staging_root = project_dir
            .join("pko-tools")
            .join("imports")
            .join("character");
        fs::create_dir_all(&staging_root).expect("create staging root");
        let outside_lab = project_dir.join("outside.lab");
        fs::write(&outside_lab, b"lab").expect("write outside lab");
        let staged_model = staging_root.join("model").join("character");
        fs::create_dir_all(&staged_model).expect("create staged model dir");
        let lgo = staged_model.join("3001000000.lgo");
        fs::write(&lgo, b"lgo").expect("write staged lgo");

        let error = install_imported_character_files_to_client(
            &project_dir,
            &staging_root,
            &outside_lab,
            &[lgo],
            &[],
            false,
        )
        .expect_err("outside source should be rejected")
        .to_string();

        assert!(
            error.contains("outside character import staging directory"),
            "unexpected error: {error}"
        );

        fs::remove_dir_all(&project_dir).ok();
    }

    #[test]
    fn install_refuses_to_overwrite_existing_client_files_by_default() {
        let project_dir = temp_root("overwrite_guard");
        let staging_root = project_dir
            .join("pko-tools")
            .join("imports")
            .join("character");
        let staged_animation = staging_root.join("animation");
        let staged_model = staging_root.join("model").join("character");
        fs::create_dir_all(&staged_animation).expect("create staged animation dir");
        fs::create_dir_all(&staged_model).expect("create staged model dir");

        let lab = staged_animation.join("3001.lab");
        let lgo = staged_model.join("3001000000.lgo");
        fs::write(&lab, b"new lab").expect("write staged lab");
        fs::write(&lgo, b"new lgo").expect("write staged lgo");

        let target_animation = project_dir.join("animation");
        fs::create_dir_all(&target_animation).expect("create target animation dir");
        fs::write(target_animation.join("3001.lab"), b"existing").expect("write existing lab");

        let error = install_imported_character_files_to_client(
            &project_dir,
            &staging_root,
            &lab,
            &[lgo],
            &[],
            false,
        )
        .expect_err("existing target should be rejected")
        .to_string();

        assert!(
            error.contains("Target file already exists"),
            "unexpected error: {error}"
        );
        assert_eq!(
            fs::read(target_animation.join("3001.lab")).expect("read existing lab"),
            b"existing"
        );

        fs::remove_dir_all(&project_dir).ok();
    }

    #[test]
    fn install_overwrites_existing_client_files_when_enabled() {
        let project_dir = temp_root("overwrite_enabled");
        let staging_root = project_dir
            .join("pko-tools")
            .join("imports")
            .join("character");
        let staged_animation = staging_root.join("animation");
        let staged_model = staging_root.join("model").join("character");
        let staged_texture = staging_root.join("texture").join("character");
        fs::create_dir_all(&staged_animation).expect("create staged animation dir");
        fs::create_dir_all(&staged_model).expect("create staged model dir");
        fs::create_dir_all(&staged_texture).expect("create staged texture dir");

        let lab = staged_animation.join("3001.lab");
        let lgo = staged_model.join("3001000000.lgo");
        let texture = staged_texture.join("3001000000.bmp");
        fs::write(&lab, b"new lab").expect("write staged lab");
        fs::write(&lgo, b"new lgo").expect("write staged lgo");
        fs::write(&texture, b"new texture").expect("write staged texture");

        let target_animation = project_dir.join("animation");
        let target_model = project_dir.join("model").join("character");
        let target_texture = project_dir.join("texture").join("character");
        fs::create_dir_all(&target_animation).expect("create target animation dir");
        fs::create_dir_all(&target_model).expect("create target model dir");
        fs::create_dir_all(&target_texture).expect("create target texture dir");
        fs::write(target_animation.join("3001.lab"), b"old lab").expect("write old lab");
        fs::write(target_model.join("3001000000.lgo"), b"old lgo").expect("write old lgo");
        fs::write(target_texture.join("3001000000.bmp"), b"old texture")
            .expect("write old texture");

        let result = install_imported_character_files_to_client(
            &project_dir,
            &staging_root,
            &lab,
            &[lgo],
            &[texture],
            true,
        )
        .expect("overwrite staged character files");

        assert_eq!(result.installed_count, 3);
        assert_eq!(
            fs::read(target_animation.join("3001.lab")).expect("read target lab"),
            b"new lab"
        );
        assert_eq!(
            fs::read(target_model.join("3001000000.lgo")).expect("read target lgo"),
            b"new lgo"
        );
        assert_eq!(
            fs::read(target_texture.join("3001000000.bmp")).expect("read target texture"),
            b"new texture"
        );

        fs::remove_dir_all(&project_dir).ok();
    }

    #[test]
    fn client_compatibility_preflight_accepts_installed_known_good_character_files() {
        let project_dir = temp_root("client_preflight_pass");
        let table_dir = project_dir.join("scripts").join("table");
        let animation_dir = project_dir.join("animation");
        let model_dir = project_dir.join("model").join("character");
        let texture_dir = project_dir.join("texture").join("character");
        fs::create_dir_all(&table_dir).expect("create table dir");
        fs::create_dir_all(&animation_dir).expect("create animation dir");
        fs::create_dir_all(&model_dir).expect("create model dir");
        fs::create_dir_all(&texture_dir).expect("create texture dir");

        fs::write(
            table_dir.join("CharacterInfo.txt"),
            format!("{}\n", character_info_row(88, 88, 1)),
        )
        .expect("write CharacterInfo");
        fs::copy(
            fixture_path("tests/fixtures/known_good/0088.lab"),
            animation_dir.join("0088.lab"),
        )
        .expect("copy lab fixture");
        fs::copy(
            fixture_path("tests/fixtures/known_good/0088000000.lgo"),
            model_dir.join("0088000000.lgo"),
        )
        .expect("copy lgo fixture");
        fs::copy(
            fixture_path("tests/fixtures/texture/character/0088000000.bmp"),
            texture_dir.join("0088000000.bmp"),
        )
        .expect("copy texture fixture");

        let report = check_installed_character_client_compatibility(&project_dir, 88)
            .expect("run compatibility preflight");

        assert!(report.compatible, "unexpected errors: {:?}", report.errors);
        assert_eq!(report.character_id, Some(88));
        assert_eq!(report.animation_file.as_deref(), Some("0088.lab"));
        assert_eq!(report.lgo_files, vec!["0088000000.lgo"]);
        assert_eq!(report.texture_files, vec!["0088000000.bmp"]);

        fs::remove_dir_all(&project_dir).ok();
    }

    #[test]
    fn client_compatibility_preflight_accepts_generated_import_install() {
        let project_dir = temp_root("client_preflight_generated_import");
        let table_dir = project_dir.join("scripts").join("table");
        fs::create_dir_all(&table_dir).expect("create table dir");
        fs::write(
            table_dir.join("CharacterInfo.txt"),
            format!("{}\n", character_info_row(725, 725, 2)),
        )
        .expect("write CharacterInfo");

        let lab_path = fixture_path("tests/fixtures/known_good/0725.lab");
        let lgo_paths = vec![
            fixture_path("tests/fixtures/known_good/0725000000.lgo"),
            fixture_path("tests/fixtures/known_good/0725000001.lgo"),
        ];
        let fixture_project_dir = fixture_path("tests/fixtures");
        let gltf_json = crate::character::build_character_gltf_json_from_files(
            &lab_path,
            &lgo_paths,
            &fixture_project_dir,
            None,
        )
        .expect("export Black Dragon to glTF");
        let gltf_root: gltf::json::Root =
            serde_json::from_str(&gltf_json).expect("deserialize exported glTF root");
        let gltf_doc =
            gltf::json::deserialize::from_str(&gltf_json).expect("deserialize exported glTF");
        let gltf_doc = gltf::Document::from_json(gltf_doc).expect("create glTF document");
        let buffers = decode_inline_buffers(&gltf_root);
        let images = decode_inline_images(&gltf_root);

        let import_root = project_dir
            .join("pko-tools")
            .join("imports")
            .join("character");
        let import_result = Character::import_gltf_with_char_id_to_dir(
            gltf_doc,
            buffers,
            images,
            725,
            &import_root,
        )
        .expect("import generated glTF into staged client layout");

        let install_result = install_imported_character_files_to_client(
            &project_dir,
            &import_root,
            &import_result.animation_file,
            &import_result.mesh_files,
            &import_result.texture_files,
            false,
        )
        .expect("install staged imported character files into client layout");

        assert_eq!(install_result.installed_count, 4);

        let report = check_installed_character_client_compatibility(&project_dir, 725)
            .expect("run compatibility preflight");

        assert!(report.compatible, "unexpected errors: {:?}", report.errors);
        assert_eq!(report.character_id, Some(725));
        assert_eq!(report.animation_file.as_deref(), Some("0725.lab"));
        assert_eq!(report.lgo_files, vec!["0725000000.lgo", "0725000001.lgo"]);
        assert_eq!(report.texture_files, vec!["0725000000.bmp"]);

        fs::remove_dir_all(&project_dir).ok();
    }

    fn assert_generated_main_character_import_install_preflight_accepts(character_id: u32) {
        let client_project_dir = PathBuf::from(r"E:\gamedev\mp-client-source\Client\client");
        if !client_project_dir.exists() {
            eprintln!(
                "Golden client path missing, skipping: {}",
                client_project_dir.display()
            );
            return;
        }

        let characters = parse_character_table(&client_project_dir)
            .expect("Golden client CharacterInfo.txt should parse");

        let character = characters
            .iter()
            .find(|character| character.id == character_id)
            .unwrap_or_else(|| panic!("CharacterInfo row {character_id} should exist"));
        let gltf_json = character
            .get_gltf_json(&client_project_dir, None)
            .unwrap_or_else(|error| panic!("Character {character_id} glTF export failed: {error}"));
        let gltf_root: gltf::json::Root =
            serde_json::from_str(&gltf_json).expect("deserialize exported glTF root");
        let gltf_doc =
            gltf::json::deserialize::from_str(&gltf_json).expect("deserialize exported glTF");
        let gltf_doc = gltf::Document::from_json(gltf_doc).expect("create glTF document");
        let buffers = decode_inline_buffers(&gltf_root);
        let images = decode_inline_images(&gltf_root);

        let project_dir = temp_root(&format!("client_preflight_generated_main_{character_id}"));
        let table_dir = project_dir.join("scripts").join("table");
        fs::create_dir_all(&table_dir).expect("create table dir");
        for table_name in ["CharacterInfo.txt", "ItemInfo.txt"] {
            fs::copy(
                client_project_dir
                    .join("scripts")
                    .join("table")
                    .join(table_name),
                table_dir.join(table_name),
            )
            .unwrap_or_else(|error| panic!("copy golden client table {table_name}: {error}"));
        }

        let import_root = project_dir
            .join("pko-tools")
            .join("imports")
            .join("character");
        let model_id = character.model as u32;
        let import_result = Character::import_gltf_with_char_id_to_dir(
            gltf_doc,
            buffers,
            images,
            model_id,
            &import_root,
        )
        .unwrap_or_else(|error| {
            panic!("import generated main-character glTF {character_id}: {error}")
        });

        assert_eq!(
            import_result.mesh_count, 5,
            "main character {character_id} should generate five LGO parts"
        );

        let install_result = install_imported_character_files_to_client(
            &project_dir,
            &import_root,
            &import_result.animation_file,
            &import_result.mesh_files,
            &import_result.texture_files,
            false,
        )
        .unwrap_or_else(|error| {
            panic!("install generated main-character files {character_id}: {error}")
        });
        assert_eq!(
            install_result.installed_count,
            1 + import_result.mesh_files.len() + import_result.texture_files.len()
        );

        let original_lab = client_project_dir
            .join("animation")
            .join(import_result.animation_file.file_name().unwrap());
        assert_binary_files_equal(&original_lab, &import_result.animation_file);

        for mesh_file in &import_result.mesh_files {
            let original_lgo = client_project_dir
                .join("model")
                .join("character")
                .join(mesh_file.file_name().unwrap());
            assert_binary_files_equal(&original_lgo, mesh_file);
        }

        for texture_file in &import_result.texture_files {
            let original_texture = client_project_dir
                .join("texture")
                .join("character")
                .join(texture_file.file_name().unwrap());
            assert_binary_files_equal(&original_texture, texture_file);
        }

        let report = check_installed_character_client_compatibility(&project_dir, model_id)
            .unwrap_or_else(|error| {
                panic!("run compatibility preflight for character {character_id}: {error}")
            });

        assert!(
            report.compatible,
            "generated main character {character_id} should be client-compatible; errors: {:?}",
            report.errors
        );
        assert_eq!(report.character_id, Some(character_id));
        let expected_animation = format!("{model_id:0>4}.lab");
        assert_eq!(
            report.animation_file.as_deref(),
            Some(expected_animation.as_str())
        );
        assert_eq!(
            report.lgo_files.len(),
            5,
            "generated main character {character_id} should resolve five installed LGOs"
        );
        assert!(
            !report.texture_files.is_empty(),
            "generated main character {character_id} should install referenced textures"
        );

        fs::remove_dir_all(&project_dir).ok();
    }

    #[test]
    fn client_compatibility_preflight_accepts_generated_lance_import_install() {
        assert_generated_main_character_import_install_preflight_accepts(1);
    }

    #[test]
    fn client_compatibility_preflight_accepts_generated_phyllis_import_install() {
        assert_generated_main_character_import_install_preflight_accepts(2);
    }

    #[test]
    fn client_compatibility_preflight_accepts_generated_carsise_import_install() {
        assert_generated_main_character_import_install_preflight_accepts(3);
    }

    #[test]
    fn client_compatibility_preflight_accepts_generated_ami_import_install() {
        assert_generated_main_character_import_install_preflight_accepts(4);
    }

    #[test]
    fn client_compatibility_preflight_rejects_unloadable_texture_bytes() {
        let project_dir = temp_root("client_preflight_bad_texture");
        let table_dir = project_dir.join("scripts").join("table");
        let animation_dir = project_dir.join("animation");
        let model_dir = project_dir.join("model").join("character");
        let texture_dir = project_dir.join("texture").join("character");
        fs::create_dir_all(&table_dir).expect("create table dir");
        fs::create_dir_all(&animation_dir).expect("create animation dir");
        fs::create_dir_all(&model_dir).expect("create model dir");
        fs::create_dir_all(&texture_dir).expect("create texture dir");

        fs::write(
            table_dir.join("CharacterInfo.txt"),
            format!("{}\n", character_info_row(88, 88, 1)),
        )
        .expect("write CharacterInfo");
        fs::copy(
            fixture_path("tests/fixtures/known_good/0088.lab"),
            animation_dir.join("0088.lab"),
        )
        .expect("copy lab fixture");
        fs::copy(
            fixture_path("tests/fixtures/known_good/0088000000.lgo"),
            model_dir.join("0088000000.lgo"),
        )
        .expect("copy lgo fixture");
        fs::write(texture_dir.join("0088000000.bmp"), b"not a bmp").expect("write corrupt texture");

        let report = check_installed_character_client_compatibility(&project_dir, 88)
            .expect("run compatibility preflight");

        assert!(!report.compatible);
        assert!(
            report
                .errors
                .iter()
                .any(|error| error.contains("failed to decode as a client-loadable texture")),
            "unexpected errors: {:?}",
            report.errors
        );

        fs::remove_dir_all(&project_dir).ok();
    }

    #[test]
    fn client_compatibility_preflight_rejects_lgo_bone_indices_outside_lab() {
        let project_dir = temp_root("client_preflight_bad_bone_index");
        let table_dir = project_dir.join("scripts").join("table");
        let animation_dir = project_dir.join("animation");
        let model_dir = project_dir.join("model").join("character");
        let texture_dir = project_dir.join("texture").join("character");
        fs::create_dir_all(&table_dir).expect("create table dir");
        fs::create_dir_all(&animation_dir).expect("create animation dir");
        fs::create_dir_all(&model_dir).expect("create model dir");
        fs::create_dir_all(&texture_dir).expect("create texture dir");

        fs::write(
            table_dir.join("CharacterInfo.txt"),
            format!("{}\n", character_info_row(88, 88, 1)),
        )
        .expect("write CharacterInfo");
        let lab_path = fixture_path("tests/fixtures/known_good/0088.lab");
        fs::copy(&lab_path, animation_dir.join("0088.lab")).expect("copy lab fixture");
        fs::copy(
            fixture_path("tests/fixtures/texture/character/0088000000.bmp"),
            texture_dir.join("0088000000.bmp"),
        )
        .expect("copy texture fixture");

        let lab = crate::animation::character::LwBoneFile::from_file(lab_path)
            .expect("parse lab fixture");
        let mut model = CharacterGeometricModel::from_file(fixture_path(
            "tests/fixtures/known_good/0088000000.lgo",
        ))
        .expect("parse lgo fixture");
        let mesh = model
            .mesh_info
            .as_mut()
            .expect("fixture should have mesh info");
        let first_bone = mesh
            .bone_index_seq
            .first_mut()
            .expect("fixture should have bone indices");
        *first_bone = lab.base_seq.len() as u32;
        write_lgo_fixture(&model_dir.join("0088000000.lgo"), &model);

        let report = check_installed_character_client_compatibility(&project_dir, 88)
            .expect("run compatibility preflight");

        assert!(!report.compatible);
        assert!(
            report
                .errors
                .iter()
                .any(|error| error.contains("bone_index_seq[0] references LAB bone")),
            "unexpected errors: {:?}",
            report.errors
        );

        fs::remove_dir_all(&project_dir).ok();
    }

    #[test]
    fn client_compatibility_preflight_rejects_lab_bone_parent_outside_range() {
        let project_dir = temp_root("client_preflight_bad_lab_parent");
        let table_dir = project_dir.join("scripts").join("table");
        let animation_dir = project_dir.join("animation");
        let model_dir = project_dir.join("model").join("character");
        let texture_dir = project_dir.join("texture").join("character");
        fs::create_dir_all(&table_dir).expect("create table dir");
        fs::create_dir_all(&animation_dir).expect("create animation dir");
        fs::create_dir_all(&model_dir).expect("create model dir");
        fs::create_dir_all(&texture_dir).expect("create texture dir");

        fs::write(
            table_dir.join("CharacterInfo.txt"),
            format!("{}\n", character_info_row(88, 88, 1)),
        )
        .expect("write CharacterInfo");
        fs::copy(
            fixture_path("tests/fixtures/known_good/0088000000.lgo"),
            model_dir.join("0088000000.lgo"),
        )
        .expect("copy lgo fixture");
        fs::copy(
            fixture_path("tests/fixtures/texture/character/0088000000.bmp"),
            texture_dir.join("0088000000.bmp"),
        )
        .expect("copy texture fixture");

        let mut lab = crate::animation::character::LwBoneFile::from_file(fixture_path(
            "tests/fixtures/known_good/0088.lab",
        ))
        .expect("parse lab fixture");
        let bone_count = lab.base_seq.len() as u32;
        lab.base_seq
            .first_mut()
            .expect("fixture should have bones")
            .parent_id = bone_count;
        write_lab_fixture(&animation_dir.join("0088.lab"), &lab);

        let report = check_installed_character_client_compatibility(&project_dir, 88)
            .expect("run compatibility preflight");

        assert!(!report.compatible, "expected error, got {:?}", report);
        assert!(
            report
                .errors
                .iter()
                .any(|error| error.contains("bone 0 parent_id")),
            "unexpected errors: {:?}",
            report.errors
        );

        fs::remove_dir_all(&project_dir).ok();
    }

    #[test]
    fn client_compatibility_preflight_rejects_lab_dummy_parent_outside_range() {
        let project_dir = temp_root("client_preflight_bad_lab_dummy_parent");
        let table_dir = project_dir.join("scripts").join("table");
        let animation_dir = project_dir.join("animation");
        let model_dir = project_dir.join("model").join("character");
        let texture_dir = project_dir.join("texture").join("character");
        fs::create_dir_all(&table_dir).expect("create table dir");
        fs::create_dir_all(&animation_dir).expect("create animation dir");
        fs::create_dir_all(&model_dir).expect("create model dir");
        fs::create_dir_all(&texture_dir).expect("create texture dir");

        fs::write(
            table_dir.join("CharacterInfo.txt"),
            format!("{}\n", character_info_row(88, 88, 1)),
        )
        .expect("write CharacterInfo");
        fs::copy(
            fixture_path("tests/fixtures/known_good/0088000000.lgo"),
            model_dir.join("0088000000.lgo"),
        )
        .expect("copy lgo fixture");
        fs::copy(
            fixture_path("tests/fixtures/texture/character/0088000000.bmp"),
            texture_dir.join("0088000000.bmp"),
        )
        .expect("copy texture fixture");

        let mut lab = crate::animation::character::LwBoneFile::from_file(fixture_path(
            "tests/fixtures/known_good/0088.lab",
        ))
        .expect("parse lab fixture");
        let bone_count = lab.base_seq.len() as u32;
        lab.dummy_seq
            .first_mut()
            .expect("fixture should have dummies")
            .parent_bone_id = bone_count;
        write_lab_fixture(&animation_dir.join("0088.lab"), &lab);

        let report = check_installed_character_client_compatibility(&project_dir, 88)
            .expect("run compatibility preflight");

        assert!(!report.compatible, "expected error, got {:?}", report);
        assert!(
            report
                .errors
                .iter()
                .any(|error| error.contains("dummy 0 parent_bone_id")),
            "unexpected errors: {:?}",
            report.errors
        );

        fs::remove_dir_all(&project_dir).ok();
    }

    #[test]
    fn client_compatibility_preflight_rejects_lab_dummy_id_outside_client_range() {
        let project_dir = temp_root("client_preflight_bad_lab_dummy_id");
        let table_dir = project_dir.join("scripts").join("table");
        let animation_dir = project_dir.join("animation");
        let model_dir = project_dir.join("model").join("character");
        let texture_dir = project_dir.join("texture").join("character");
        fs::create_dir_all(&table_dir).expect("create table dir");
        fs::create_dir_all(&animation_dir).expect("create animation dir");
        fs::create_dir_all(&model_dir).expect("create model dir");
        fs::create_dir_all(&texture_dir).expect("create texture dir");

        fs::write(
            table_dir.join("CharacterInfo.txt"),
            format!("{}\n", character_info_row(88, 88, 1)),
        )
        .expect("write CharacterInfo");
        fs::copy(
            fixture_path("tests/fixtures/known_good/0088000000.lgo"),
            model_dir.join("0088000000.lgo"),
        )
        .expect("copy lgo fixture");
        fs::copy(
            fixture_path("tests/fixtures/texture/character/0088000000.bmp"),
            texture_dir.join("0088000000.bmp"),
        )
        .expect("copy texture fixture");

        let mut lab = crate::animation::character::LwBoneFile::from_file(fixture_path(
            "tests/fixtures/known_good/0088.lab",
        ))
        .expect("parse lab fixture");
        lab.dummy_seq
            .first_mut()
            .expect("fixture should have dummies")
            .id = 64;
        write_lab_fixture(&animation_dir.join("0088.lab"), &lab);

        let report = check_installed_character_client_compatibility(&project_dir, 88)
            .expect("run compatibility preflight");

        assert!(!report.compatible);
        assert!(
            report
                .errors
                .iter()
                .any(|error| error.contains("dummy 0 id")),
            "unexpected errors: {:?}",
            report.errors
        );

        fs::remove_dir_all(&project_dir).ok();
    }

    #[test]
    fn client_compatibility_preflight_rejects_blend_indices_outside_lgo_bone_palette() {
        let project_dir = temp_root("client_preflight_bad_blend_index");
        let table_dir = project_dir.join("scripts").join("table");
        let animation_dir = project_dir.join("animation");
        let model_dir = project_dir.join("model").join("character");
        let texture_dir = project_dir.join("texture").join("character");
        fs::create_dir_all(&table_dir).expect("create table dir");
        fs::create_dir_all(&animation_dir).expect("create animation dir");
        fs::create_dir_all(&model_dir).expect("create model dir");
        fs::create_dir_all(&texture_dir).expect("create texture dir");

        fs::write(
            table_dir.join("CharacterInfo.txt"),
            format!("{}\n", character_info_row(88, 88, 1)),
        )
        .expect("write CharacterInfo");
        fs::copy(
            fixture_path("tests/fixtures/known_good/0088.lab"),
            animation_dir.join("0088.lab"),
        )
        .expect("copy lab fixture");
        fs::copy(
            fixture_path("tests/fixtures/texture/character/0088000000.bmp"),
            texture_dir.join("0088000000.bmp"),
        )
        .expect("copy texture fixture");

        let mut model = CharacterGeometricModel::from_file(fixture_path(
            "tests/fixtures/known_good/0088000000.lgo",
        ))
        .expect("parse lgo fixture");
        let mesh = model
            .mesh_info
            .as_mut()
            .expect("fixture should have mesh info");
        let invalid_palette_index = u8::try_from(mesh.bone_index_seq.len())
            .expect("fixture bone palette should fit in a packed byte");
        let first_blend = mesh
            .blend_seq
            .first_mut()
            .expect("fixture should have vertex blend records");
        first_blend.indexd = u32::from_le_bytes([invalid_palette_index, 0, 0, 0]);
        first_blend.weight[0] = 1.0;
        write_lgo_fixture(&model_dir.join("0088000000.lgo"), &model);

        let report = check_installed_character_client_compatibility(&project_dir, 88)
            .expect("run compatibility preflight");

        assert!(!report.compatible);
        assert!(
            report
                .errors
                .iter()
                .any(|error| error.contains("references bone palette index")),
            "unexpected errors: {:?}",
            report.errors
        );

        fs::remove_dir_all(&project_dir).ok();
    }

    #[test]
    fn client_compatibility_preflight_rejects_lgo_indices_outside_vertex_buffer() {
        let project_dir = temp_root("client_preflight_bad_vertex_index");
        let table_dir = project_dir.join("scripts").join("table");
        let animation_dir = project_dir.join("animation");
        let model_dir = project_dir.join("model").join("character");
        let texture_dir = project_dir.join("texture").join("character");
        fs::create_dir_all(&table_dir).expect("create table dir");
        fs::create_dir_all(&animation_dir).expect("create animation dir");
        fs::create_dir_all(&model_dir).expect("create model dir");
        fs::create_dir_all(&texture_dir).expect("create texture dir");

        fs::write(
            table_dir.join("CharacterInfo.txt"),
            format!("{}\n", character_info_row(88, 88, 1)),
        )
        .expect("write CharacterInfo");
        fs::copy(
            fixture_path("tests/fixtures/known_good/0088.lab"),
            animation_dir.join("0088.lab"),
        )
        .expect("copy lab fixture");
        fs::copy(
            fixture_path("tests/fixtures/texture/character/0088000000.bmp"),
            texture_dir.join("0088000000.bmp"),
        )
        .expect("copy texture fixture");

        let mut model = CharacterGeometricModel::from_file(fixture_path(
            "tests/fixtures/known_good/0088000000.lgo",
        ))
        .expect("parse lgo fixture");
        let mesh = model
            .mesh_info
            .as_mut()
            .expect("fixture should have mesh info");
        mesh.index_seq[0] = mesh.vertex_seq.len() as u32;
        write_lgo_fixture(&model_dir.join("0088000000.lgo"), &model);

        let report = check_installed_character_client_compatibility(&project_dir, 88)
            .expect("run compatibility preflight");

        assert!(!report.compatible);
        assert!(
            report
                .errors
                .iter()
                .any(|error| error.contains("index_seq[0] references vertex")),
            "unexpected errors: {:?}",
            report.errors
        );

        fs::remove_dir_all(&project_dir).ok();
    }

    #[test]
    fn client_compatibility_preflight_rejects_lgo_indices_outside_client_u16_range() {
        let project_dir = temp_root("client_preflight_bad_u16_index");
        let table_dir = project_dir.join("scripts").join("table");
        let animation_dir = project_dir.join("animation");
        let model_dir = project_dir.join("model").join("character");
        let texture_dir = project_dir.join("texture").join("character");
        fs::create_dir_all(&table_dir).expect("create table dir");
        fs::create_dir_all(&animation_dir).expect("create animation dir");
        fs::create_dir_all(&model_dir).expect("create model dir");
        fs::create_dir_all(&texture_dir).expect("create texture dir");

        fs::write(
            table_dir.join("CharacterInfo.txt"),
            format!("{}\n", character_info_row(88, 88, 1)),
        )
        .expect("write CharacterInfo");
        fs::copy(
            fixture_path("tests/fixtures/known_good/0088.lab"),
            animation_dir.join("0088.lab"),
        )
        .expect("copy lab fixture");
        fs::copy(
            fixture_path("tests/fixtures/texture/character/0088000000.bmp"),
            texture_dir.join("0088000000.bmp"),
        )
        .expect("copy texture fixture");

        let mut model = CharacterGeometricModel::from_file(fixture_path(
            "tests/fixtures/known_good/0088000000.lgo",
        ))
        .expect("parse lgo fixture");
        let mesh_size = {
            let mesh = model
                .mesh_info
                .as_mut()
                .expect("fixture should have mesh info");
            let target_vertex_count = u16::MAX as usize + 2;
            let sample_vertex = mesh
                .vertex_seq
                .first()
                .expect("fixture should have vertices")
                .clone();
            mesh.vertex_seq.resize(target_vertex_count, sample_vertex);

            if !mesh.normal_seq.is_empty() {
                let sample = mesh.normal_seq[0].clone();
                mesh.normal_seq.resize(target_vertex_count, sample);
            }
            for texcoords in &mut mesh.texcoord_seq {
                if !texcoords.is_empty() {
                    let sample = texcoords[0].clone();
                    texcoords.resize(target_vertex_count, sample);
                }
            }
            if !mesh.vercol_seq.is_empty() {
                let sample = mesh.vercol_seq[0];
                mesh.vercol_seq.resize(target_vertex_count, sample);
            }
            if !mesh.blend_seq.is_empty() {
                let sample = mesh.blend_seq[0].clone();
                mesh.blend_seq.resize(target_vertex_count, sample);
            }

            mesh.header.vertex_num = target_vertex_count as u32;
            mesh.index_seq[0] = u16::MAX as u32 + 1;
            let first_subset = mesh
                .subset_seq
                .first_mut()
                .expect("fixture should have a subset");
            first_subset.min_index = 0;
            first_subset.vertex_num = target_vertex_count as u32;
            mesh.get_size()
        };
        model.header.mesh_size = mesh_size;
        write_lgo_fixture(&model_dir.join("0088000000.lgo"), &model);

        let report = check_installed_character_client_compatibility(&project_dir, 88)
            .expect("run compatibility preflight");

        assert!(!report.compatible);
        assert!(
            report
                .errors
                .iter()
                .any(|error| error.contains("exceeds PKO client 16-bit index buffer range")),
            "unexpected errors: {:?}",
            report.errors
        );

        fs::remove_dir_all(&project_dir).ok();
    }

    #[test]
    fn client_compatibility_preflight_rejects_lgo_fvf_unsupported_by_client_renderer() {
        let project_dir = temp_root("client_preflight_bad_fvf");
        let table_dir = project_dir.join("scripts").join("table");
        let animation_dir = project_dir.join("animation");
        let model_dir = project_dir.join("model").join("character");
        let texture_dir = project_dir.join("texture").join("character");
        fs::create_dir_all(&table_dir).expect("create table dir");
        fs::create_dir_all(&animation_dir).expect("create animation dir");
        fs::create_dir_all(&model_dir).expect("create model dir");
        fs::create_dir_all(&texture_dir).expect("create texture dir");

        fs::write(
            table_dir.join("CharacterInfo.txt"),
            format!("{}\n", character_info_row(88, 88, 1)),
        )
        .expect("write CharacterInfo");
        fs::copy(
            fixture_path("tests/fixtures/known_good/0088.lab"),
            animation_dir.join("0088.lab"),
        )
        .expect("copy lab fixture");
        fs::copy(
            fixture_path("tests/fixtures/texture/character/0088000000.bmp"),
            texture_dir.join("0088000000.bmp"),
        )
        .expect("copy texture fixture");

        let mut model = CharacterGeometricModel::from_file(fixture_path(
            "tests/fixtures/known_good/0088000000.lgo",
        ))
        .expect("parse lgo fixture");
        let mesh = model
            .mesh_info
            .as_mut()
            .expect("fixture should have mesh info");
        mesh.header.fvf |= crate::character::mesh::D3DFVF_SPECULAR;
        model.header.mesh_size = mesh.get_size();
        write_lgo_fixture(&model_dir.join("0088000000.lgo"), &model);

        let report = check_installed_character_client_compatibility(&project_dir, 88)
            .expect("run compatibility preflight");

        assert!(!report.compatible);
        assert!(
            report
                .errors
                .iter()
                .any(|error| error.contains("unsupported FVF")),
            "unexpected errors: {:?}",
            report.errors
        );

        fs::remove_dir_all(&project_dir).ok();
    }

    #[test]
    fn client_compatibility_preflight_rejects_skinned_fvf_without_blend_records() {
        let project_dir = temp_root("client_preflight_skinned_fvf_without_blends");
        let table_dir = project_dir.join("scripts").join("table");
        let animation_dir = project_dir.join("animation");
        let model_dir = project_dir.join("model").join("character");
        let texture_dir = project_dir.join("texture").join("character");
        fs::create_dir_all(&table_dir).expect("create table dir");
        fs::create_dir_all(&animation_dir).expect("create animation dir");
        fs::create_dir_all(&model_dir).expect("create model dir");
        fs::create_dir_all(&texture_dir).expect("create texture dir");

        fs::write(
            table_dir.join("CharacterInfo.txt"),
            format!("{}\n", character_info_row(88, 88, 1)),
        )
        .expect("write CharacterInfo");
        fs::copy(
            fixture_path("tests/fixtures/known_good/0088.lab"),
            animation_dir.join("0088.lab"),
        )
        .expect("copy lab fixture");
        fs::copy(
            fixture_path("tests/fixtures/texture/character/0088000000.bmp"),
            texture_dir.join("0088000000.bmp"),
        )
        .expect("copy texture fixture");

        let mut model = CharacterGeometricModel::from_file(fixture_path(
            "tests/fixtures/known_good/0088000000.lgo",
        ))
        .expect("parse lgo fixture");
        let mesh = model
            .mesh_info
            .as_mut()
            .expect("fixture should have mesh info");
        assert!(
            client_mesh_fvf_uses_blend(mesh.header.fvf),
            "fixture should use a skinned client FVF"
        );
        mesh.header.bone_index_num = 0;
        mesh.bone_index_seq.clear();
        mesh.blend_seq.clear();
        model.header.mesh_size = mesh.get_size();
        write_lgo_fixture(&model_dir.join("0088000000.lgo"), &model);

        let report = check_installed_character_client_compatibility(&project_dir, 88)
            .expect("run compatibility preflight");

        assert!(!report.compatible);
        assert!(
            report
                .errors
                .iter()
                .any(|error| error.contains("requires vertex blend records")),
            "unexpected errors: {:?}",
            report.errors
        );

        fs::remove_dir_all(&project_dir).ok();
    }

    #[test]
    fn client_compatibility_preflight_rejects_bone_palette_above_client_shader_buffer() {
        let project_dir = temp_root("client_preflight_bone_palette_overflow");
        let table_dir = project_dir.join("scripts").join("table");
        let animation_dir = project_dir.join("animation");
        let model_dir = project_dir.join("model").join("character");
        let texture_dir = project_dir.join("texture").join("character");
        fs::create_dir_all(&table_dir).expect("create table dir");
        fs::create_dir_all(&animation_dir).expect("create animation dir");
        fs::create_dir_all(&model_dir).expect("create model dir");
        fs::create_dir_all(&texture_dir).expect("create texture dir");

        fs::write(
            table_dir.join("CharacterInfo.txt"),
            format!("{}\n", character_info_row(88, 88, 1)),
        )
        .expect("write CharacterInfo");
        fs::copy(
            fixture_path("tests/fixtures/known_good/0088.lab"),
            animation_dir.join("0088.lab"),
        )
        .expect("copy lab fixture");
        fs::copy(
            fixture_path("tests/fixtures/texture/character/0088000000.bmp"),
            texture_dir.join("0088000000.bmp"),
        )
        .expect("copy texture fixture");

        let mut model = CharacterGeometricModel::from_file(fixture_path(
            "tests/fixtures/known_good/0088000000.lgo",
        ))
        .expect("parse LGO fixture");
        let mesh = model
            .mesh_info
            .as_mut()
            .expect("fixture should have mesh info");
        mesh.bone_index_seq = vec![0; 51];
        mesh.header.bone_index_num = mesh.bone_index_seq.len() as u32;
        model.header.mesh_size = mesh.get_size();
        write_lgo_fixture(&model_dir.join("0088000000.lgo"), &model);

        let report = check_installed_character_client_compatibility(&project_dir, 88)
            .expect("run compatibility preflight");

        assert!(!report.compatible);
        assert!(
            report
                .errors
                .iter()
                .any(|error| error.contains("bone palette")),
            "unexpected errors: {:?}",
            report.errors
        );

        fs::remove_dir_all(&project_dir).ok();
    }

    #[test]
    fn client_compatibility_preflight_rejects_lgo_subset_ranges_outside_index_buffer() {
        let project_dir = temp_root("client_preflight_bad_subset_range");
        let table_dir = project_dir.join("scripts").join("table");
        let animation_dir = project_dir.join("animation");
        let model_dir = project_dir.join("model").join("character");
        let texture_dir = project_dir.join("texture").join("character");
        fs::create_dir_all(&table_dir).expect("create table dir");
        fs::create_dir_all(&animation_dir).expect("create animation dir");
        fs::create_dir_all(&model_dir).expect("create model dir");
        fs::create_dir_all(&texture_dir).expect("create texture dir");

        fs::write(
            table_dir.join("CharacterInfo.txt"),
            format!("{}\n", character_info_row(88, 88, 1)),
        )
        .expect("write CharacterInfo");
        fs::copy(
            fixture_path("tests/fixtures/known_good/0088.lab"),
            animation_dir.join("0088.lab"),
        )
        .expect("copy lab fixture");
        fs::copy(
            fixture_path("tests/fixtures/texture/character/0088000000.bmp"),
            texture_dir.join("0088000000.bmp"),
        )
        .expect("copy texture fixture");

        let mut model = CharacterGeometricModel::from_file(fixture_path(
            "tests/fixtures/known_good/0088000000.lgo",
        ))
        .expect("parse lgo fixture");
        let mesh = model
            .mesh_info
            .as_mut()
            .expect("fixture should have mesh info");
        let subset = mesh
            .subset_seq
            .first_mut()
            .expect("fixture should have a subset");
        subset.start_index = mesh.index_seq.len() as u32;
        subset.primitive_num = 1;
        write_lgo_fixture(&model_dir.join("0088000000.lgo"), &model);

        let report = check_installed_character_client_compatibility(&project_dir, 88)
            .expect("run compatibility preflight");

        assert!(!report.compatible);
        assert!(
            report
                .errors
                .iter()
                .any(|error| error.contains("subset 0 index range")),
            "unexpected errors: {:?}",
            report.errors
        );

        fs::remove_dir_all(&project_dir).ok();
    }

    #[test]
    fn client_compatibility_preflight_rejects_subset_indices_outside_declared_vertex_range() {
        let project_dir = temp_root("client_preflight_bad_subset_vertex_window");
        let table_dir = project_dir.join("scripts").join("table");
        let animation_dir = project_dir.join("animation");
        let model_dir = project_dir.join("model").join("character");
        let texture_dir = project_dir.join("texture").join("character");
        fs::create_dir_all(&table_dir).expect("create table dir");
        fs::create_dir_all(&animation_dir).expect("create animation dir");
        fs::create_dir_all(&model_dir).expect("create model dir");
        fs::create_dir_all(&texture_dir).expect("create texture dir");

        fs::write(
            table_dir.join("CharacterInfo.txt"),
            format!("{}\n", character_info_row(88, 88, 1)),
        )
        .expect("write CharacterInfo");
        fs::copy(
            fixture_path("tests/fixtures/known_good/0088.lab"),
            animation_dir.join("0088.lab"),
        )
        .expect("copy lab fixture");
        fs::copy(
            fixture_path("tests/fixtures/texture/character/0088000000.bmp"),
            texture_dir.join("0088000000.bmp"),
        )
        .expect("copy texture fixture");

        let mut model = CharacterGeometricModel::from_file(fixture_path(
            "tests/fixtures/known_good/0088000000.lgo",
        ))
        .expect("parse lgo fixture");
        let mesh = model
            .mesh_info
            .as_mut()
            .expect("fixture should have mesh info");
        assert!(
            mesh.vertex_seq.len() > 3,
            "fixture should have enough vertices for the corrupt subset window"
        );
        mesh.index_seq[0] = 0;
        mesh.index_seq[1] = 1;
        mesh.index_seq[2] = 2;
        let subset = mesh
            .subset_seq
            .first_mut()
            .expect("fixture should have a subset");
        subset.start_index = 0;
        subset.primitive_num = 1;
        subset.min_index = 1;
        subset.vertex_num = 1;
        write_lgo_fixture(&model_dir.join("0088000000.lgo"), &model);

        let report = check_installed_character_client_compatibility(&project_dir, 88)
            .expect("run compatibility preflight");

        assert!(!report.compatible);
        assert!(
            report.errors.iter().any(|error| {
                error.contains("subset 0") && error.contains("outside declared subset vertex range")
            }),
            "unexpected errors: {:?}",
            report.errors
        );

        fs::remove_dir_all(&project_dir).ok();
    }

    #[test]
    fn client_compatibility_preflight_rejects_subset_material_count_mismatch() {
        let project_dir = temp_root("client_preflight_bad_subset_material_count");
        let table_dir = project_dir.join("scripts").join("table");
        let animation_dir = project_dir.join("animation");
        let model_dir = project_dir.join("model").join("character");
        let texture_dir = project_dir.join("texture").join("character");
        fs::create_dir_all(&table_dir).expect("create table dir");
        fs::create_dir_all(&animation_dir).expect("create animation dir");
        fs::create_dir_all(&model_dir).expect("create model dir");
        fs::create_dir_all(&texture_dir).expect("create texture dir");

        fs::write(
            table_dir.join("CharacterInfo.txt"),
            format!("{}\n", character_info_row(88, 88, 1)),
        )
        .expect("write CharacterInfo");
        fs::copy(
            fixture_path("tests/fixtures/known_good/0088.lab"),
            animation_dir.join("0088.lab"),
        )
        .expect("copy lab fixture");
        fs::copy(
            fixture_path("tests/fixtures/texture/character/0088000000.bmp"),
            texture_dir.join("0088000000.bmp"),
        )
        .expect("copy texture fixture");

        let mut model = CharacterGeometricModel::from_file(fixture_path(
            "tests/fixtures/known_good/0088000000.lgo",
        ))
        .expect("parse lgo fixture");
        let mesh = model
            .mesh_info
            .as_mut()
            .expect("fixture should have mesh info");
        let duplicate_subset = mesh
            .subset_seq
            .first()
            .expect("fixture should have a subset")
            .clone();
        mesh.subset_seq.push(duplicate_subset);
        mesh.header.subset_num = mesh.subset_seq.len() as u32;
        model.header.mesh_size +=
            std::mem::size_of::<crate::character::mesh::CharacterMeshSubsetInfo>() as u32;
        assert_eq!(
            model.material_seq.as_ref().map(Vec::len),
            Some(1),
            "fixture should start with one material"
        );
        write_lgo_fixture(&model_dir.join("0088000000.lgo"), &model);

        let report = check_installed_character_client_compatibility(&project_dir, 88)
            .expect("run compatibility preflight");

        assert!(!report.compatible);
        assert!(
            report
                .errors
                .iter()
                .any(|error| error.contains("has 2 mesh subsets but 1 materials")),
            "unexpected errors: {:?}",
            report.errors
        );

        fs::remove_dir_all(&project_dir).ok();
    }

    #[test]
    fn client_compatibility_preflight_rejects_subset_count_above_client_limit() {
        let project_dir = temp_root("client_preflight_too_many_subsets");
        let table_dir = project_dir.join("scripts").join("table");
        let animation_dir = project_dir.join("animation");
        let model_dir = project_dir.join("model").join("character");
        let texture_dir = project_dir.join("texture").join("character");
        fs::create_dir_all(&table_dir).expect("create table dir");
        fs::create_dir_all(&animation_dir).expect("create animation dir");
        fs::create_dir_all(&model_dir).expect("create model dir");
        fs::create_dir_all(&texture_dir).expect("create texture dir");

        fs::write(
            table_dir.join("CharacterInfo.txt"),
            format!("{}\n", character_info_row(88, 88, 1)),
        )
        .expect("write CharacterInfo");
        fs::copy(
            fixture_path("tests/fixtures/known_good/0088.lab"),
            animation_dir.join("0088.lab"),
        )
        .expect("copy lab fixture");
        fs::copy(
            fixture_path("tests/fixtures/texture/character/0088000000.bmp"),
            texture_dir.join("0088000000.bmp"),
        )
        .expect("copy texture fixture");

        let source_lgo = fixture_path("tests/fixtures/known_good/0088000000.lgo");
        let mut model = CharacterGeometricModel::from_file(source_lgo).expect("load LGO fixture");
        let mesh = model
            .mesh_info
            .as_mut()
            .expect("fixture should have a mesh");
        let duplicate_subset = mesh
            .subset_seq
            .first()
            .expect("fixture should have a subset")
            .clone();
        while mesh.subset_seq.len() <= crate::validation::limits::LW_MAX_SUBSET_NUM as usize {
            mesh.subset_seq.push(duplicate_subset.clone());
        }
        mesh.header.subset_num = mesh.subset_seq.len() as u32;
        model.header.mesh_size += ((mesh.subset_seq.len() - 1)
            * std::mem::size_of::<crate::character::mesh::CharacterMeshSubsetInfo>())
            as u32;

        let materials = model
            .material_seq
            .as_mut()
            .expect("fixture should have materials");
        let first_material = materials
            .first()
            .expect("fixture should have a material")
            .clone();
        let mut encoded_material = std::io::Cursor::new(Vec::new());
        first_material
            .write_options(&mut encoded_material, binrw::Endian::Little, ())
            .expect("encode material fixture");
        let material_entry_size = encoded_material.get_ref().len();
        while materials.len() < mesh.subset_seq.len() {
            materials.push(first_material.clone());
        }
        model.material_num = materials.len() as u32;
        model.header.mtl_size += ((materials.len() - 1) * material_entry_size) as u32;

        write_lgo_fixture(&model_dir.join("0088000000.lgo"), &model);

        let report = check_installed_character_client_compatibility(&project_dir, 88)
            .expect("run compatibility preflight");

        assert!(!report.compatible, "expected error, got {:?}", report);
        assert!(
            report
                .errors
                .iter()
                .any(|error| error.contains("exceeds PKO client subset/material limit")),
            "unexpected errors: {:?}",
            report.errors
        );

        fs::remove_dir_all(&project_dir).ok();
    }

    #[test]
    fn client_compatibility_preflight_rejects_file_texture_with_invalid_stage() {
        let project_dir = temp_root("client_preflight_bad_texture_stage");
        let table_dir = project_dir.join("scripts").join("table");
        let animation_dir = project_dir.join("animation");
        let model_dir = project_dir.join("model").join("character");
        let texture_dir = project_dir.join("texture").join("character");
        fs::create_dir_all(&table_dir).expect("create table dir");
        fs::create_dir_all(&animation_dir).expect("create animation dir");
        fs::create_dir_all(&model_dir).expect("create model dir");
        fs::create_dir_all(&texture_dir).expect("create texture dir");

        fs::write(
            table_dir.join("CharacterInfo.txt"),
            format!("{}\n", character_info_row(88, 88, 1)),
        )
        .expect("write CharacterInfo");
        fs::copy(
            fixture_path("tests/fixtures/known_good/0088.lab"),
            animation_dir.join("0088.lab"),
        )
        .expect("copy lab fixture");
        fs::copy(
            fixture_path("tests/fixtures/texture/character/0088000000.bmp"),
            texture_dir.join("0088000000.bmp"),
        )
        .expect("copy texture fixture");

        let mut model = CharacterGeometricModel::from_file(fixture_path(
            "tests/fixtures/known_good/0088000000.lgo",
        ))
        .expect("parse lgo fixture");
        let material = model
            .material_seq
            .as_mut()
            .and_then(|materials| materials.first_mut())
            .expect("fixture should have a material");
        assert_eq!(material.tex_seq[0]._type, TextureType::File);
        material.tex_seq[0].stage = crate::animation::character::LW_INVALID_INDEX;
        write_lgo_fixture(&model_dir.join("0088000000.lgo"), &model);

        let report = check_installed_character_client_compatibility(&project_dir, 88)
            .expect("run compatibility preflight");

        assert!(!report.compatible, "expected error, got {:?}", report);
        assert!(
            report
                .errors
                .iter()
                .any(|error| error.contains("file texture but has invalid texture stage")),
            "unexpected errors: {:?}",
            report.errors
        );

        fs::remove_dir_all(&project_dir).ok();
    }

    #[test]
    fn client_compatibility_preflight_rejects_file_texture_after_invalid_stage() {
        let project_dir = temp_root("client_preflight_texture_after_invalid");
        let table_dir = project_dir.join("scripts").join("table");
        let animation_dir = project_dir.join("animation");
        let model_dir = project_dir.join("model").join("character");
        let texture_dir = project_dir.join("texture").join("character");
        fs::create_dir_all(&table_dir).expect("create table dir");
        fs::create_dir_all(&animation_dir).expect("create animation dir");
        fs::create_dir_all(&model_dir).expect("create model dir");
        fs::create_dir_all(&texture_dir).expect("create texture dir");

        fs::write(
            table_dir.join("CharacterInfo.txt"),
            format!("{}\n", character_info_row(88, 88, 1)),
        )
        .expect("write CharacterInfo");
        fs::copy(
            fixture_path("tests/fixtures/known_good/0088.lab"),
            animation_dir.join("0088.lab"),
        )
        .expect("copy lab fixture");
        fs::copy(
            fixture_path("tests/fixtures/texture/character/0088000000.bmp"),
            texture_dir.join("0088000000.bmp"),
        )
        .expect("copy texture fixture");

        let mut model = CharacterGeometricModel::from_file(fixture_path(
            "tests/fixtures/known_good/0088000000.lgo",
        ))
        .expect("parse lgo fixture");
        let material = model
            .material_seq
            .as_mut()
            .and_then(|materials| materials.first_mut())
            .expect("fixture should have a material");
        let file_texture = material.tex_seq[0].clone();
        material.tex_seq[0] = crate::character::texture::TextureInfo::new();
        material.tex_seq[1] = file_texture;
        material.tex_seq[1].stage = 1;
        write_lgo_fixture(&model_dir.join("0088000000.lgo"), &model);

        let report = check_installed_character_client_compatibility(&project_dir, 88)
            .expect("run compatibility preflight");

        assert!(!report.compatible, "expected error, got {:?}", report);
        assert!(
            report
                .errors
                .iter()
                .any(|error| error.contains("after an invalid texture stage")),
            "unexpected errors: {:?}",
            report.errors
        );

        fs::remove_dir_all(&project_dir).ok();
    }

    #[test]
    fn client_compatibility_preflight_rejects_file_texture_with_mismatched_stage_slot() {
        let project_dir = temp_root("client_preflight_texture_stage_slot");
        let table_dir = project_dir.join("scripts").join("table");
        let animation_dir = project_dir.join("animation");
        let model_dir = project_dir.join("model").join("character");
        let texture_dir = project_dir.join("texture").join("character");
        fs::create_dir_all(&table_dir).expect("create table dir");
        fs::create_dir_all(&animation_dir).expect("create animation dir");
        fs::create_dir_all(&model_dir).expect("create model dir");
        fs::create_dir_all(&texture_dir).expect("create texture dir");

        fs::write(
            table_dir.join("CharacterInfo.txt"),
            format!("{}\n", character_info_row(88, 88, 1)),
        )
        .expect("write CharacterInfo");
        fs::copy(
            fixture_path("tests/fixtures/known_good/0088.lab"),
            animation_dir.join("0088.lab"),
        )
        .expect("copy lab fixture");
        fs::copy(
            fixture_path("tests/fixtures/texture/character/0088000000.bmp"),
            texture_dir.join("0088000000.bmp"),
        )
        .expect("copy texture fixture");

        let mut model = CharacterGeometricModel::from_file(fixture_path(
            "tests/fixtures/known_good/0088000000.lgo",
        ))
        .expect("parse lgo fixture");
        let material = model
            .material_seq
            .as_mut()
            .and_then(|materials| materials.first_mut())
            .expect("fixture should have a material");
        assert_eq!(material.tex_seq[0]._type, TextureType::File);
        material.tex_seq[0].stage = 1;
        write_lgo_fixture(&model_dir.join("0088000000.lgo"), &model);

        let report = check_installed_character_client_compatibility(&project_dir, 88)
            .expect("run compatibility preflight");

        assert!(!report.compatible, "expected error, got {:?}", report);
        assert!(
            report
                .errors
                .iter()
                .any(|error| error.contains("texture stage 1 does not match texture slot 0")),
            "unexpected errors: {:?}",
            report.errors
        );

        fs::remove_dir_all(&project_dir).ok();
    }

    #[test]
    fn client_compatibility_preflight_rejects_file_texture_stage_outside_client_range() {
        let project_dir = temp_root("client_preflight_texture_stage_range");
        let table_dir = project_dir.join("scripts").join("table");
        let animation_dir = project_dir.join("animation");
        let model_dir = project_dir.join("model").join("character");
        let texture_dir = project_dir.join("texture").join("character");
        fs::create_dir_all(&table_dir).expect("create table dir");
        fs::create_dir_all(&animation_dir).expect("create animation dir");
        fs::create_dir_all(&model_dir).expect("create model dir");
        fs::create_dir_all(&texture_dir).expect("create texture dir");

        fs::write(
            table_dir.join("CharacterInfo.txt"),
            format!("{}\n", character_info_row(88, 88, 1)),
        )
        .expect("write CharacterInfo");
        fs::copy(
            fixture_path("tests/fixtures/known_good/0088.lab"),
            animation_dir.join("0088.lab"),
        )
        .expect("copy lab fixture");
        fs::copy(
            fixture_path("tests/fixtures/texture/character/0088000000.bmp"),
            texture_dir.join("0088000000.bmp"),
        )
        .expect("copy texture fixture");

        let mut model = CharacterGeometricModel::from_file(fixture_path(
            "tests/fixtures/known_good/0088000000.lgo",
        ))
        .expect("parse lgo fixture");
        let material = model
            .material_seq
            .as_mut()
            .and_then(|materials| materials.first_mut())
            .expect("fixture should have a material");
        assert_eq!(material.tex_seq[0]._type, TextureType::File);
        material.tex_seq[0].stage = crate::validation::limits::LW_MAX_TEXTURESTAGE_NUM;
        write_lgo_fixture(&model_dir.join("0088000000.lgo"), &model);

        let report = check_installed_character_client_compatibility(&project_dir, 88)
            .expect("run compatibility preflight");

        assert!(!report.compatible, "expected error, got {:?}", report);
        assert!(
            report
                .errors
                .iter()
                .any(|error| error.contains("outside PKO client texture stage range")),
            "unexpected errors: {:?}",
            report.errors
        );

        fs::remove_dir_all(&project_dir).ok();
    }

    #[test]
    fn client_texture_validation_accepts_pko_encoded_bmp_bytes() {
        let project_dir = temp_root("client_texture_encoded");
        let texture_path = project_dir.join("0088000000.bmp");
        let raw = fs::read(fixture_path(
            "tests/fixtures/texture/character/0088000000.bmp",
        ))
        .expect("read texture fixture");
        let encoded = crate::item::model::encode_pko_texture(&raw);
        fs::write(&texture_path, encoded).expect("write encoded texture");

        validate_client_texture_file(&texture_path).expect("encoded BMP should validate");

        fs::remove_dir_all(&project_dir).ok();
    }

    #[test]
    fn client_compatibility_preflight_accepts_golden_main_character_item_parts() {
        let client_project_dir = PathBuf::from(r"E:\gamedev\mp-client-source\Client\client");
        if !client_project_dir.exists() {
            eprintln!(
                "Golden client path missing, skipping: {}",
                client_project_dir.display()
            );
            return;
        }

        let expected = [
            (
                0,
                1,
                "0000.lab",
                [
                    "0000000001.lgo",
                    "0000000000.lgo",
                    "0000610002.lgo",
                    "0000610003.lgo",
                    "0000610004.lgo",
                ],
            ),
            (
                1,
                2,
                "0001.lab",
                [
                    "0001000001.lgo",
                    "0001000000.lgo",
                    "0001610002.lgo",
                    "0001610003.lgo",
                    "0001610004.lgo",
                ],
            ),
            (
                2,
                3,
                "0002.lab",
                [
                    "0002000001.lgo",
                    "0002000000.lgo",
                    "0002610002.lgo",
                    "0002610003.lgo",
                    "0002610004.lgo",
                ],
            ),
            (
                3,
                4,
                "0003.lab",
                [
                    "0003610001.lgo",
                    "0003000000.lgo",
                    "0003610002.lgo",
                    "0003610003.lgo",
                    "0003610004.lgo",
                ],
            ),
        ];

        for (model_id, character_id, animation_file, lgo_files) in expected {
            let report =
                check_installed_character_client_compatibility(&client_project_dir, model_id)
                    .unwrap_or_else(|error| {
                        panic!("run compatibility preflight for model ID {model_id}: {error}")
                    });

            assert!(
                report.compatible,
                "model ID {model_id} should be client-compatible; errors: {:?}",
                report.errors
            );
            assert_eq!(report.character_id, Some(character_id));
            assert_eq!(report.animation_file.as_deref(), Some(animation_file));
            assert_eq!(report.lgo_files, lgo_files);
            assert!(
                !report.texture_files.is_empty(),
                "model ID {model_id} should report referenced textures"
            );
        }
    }

    #[test]
    fn client_compatibility_preflight_reports_unregistered_model_id() {
        let project_dir = temp_root("client_preflight_unregistered");
        let table_dir = project_dir.join("scripts").join("table");
        fs::create_dir_all(&table_dir).expect("create table dir");
        fs::write(
            table_dir.join("CharacterInfo.txt"),
            format!("{}\n", character_info_row(7, 100, 1)),
        )
        .expect("write CharacterInfo");

        let report = check_installed_character_client_compatibility(&project_dir, 3001)
            .expect("run compatibility preflight");

        assert!(!report.compatible);
        assert!(report
            .errors
            .iter()
            .any(|error| error.contains("CharacterInfo.txt has no row")));
        assert!(report.lgo_files.is_empty());

        fs::remove_dir_all(&project_dir).ok();
    }
}
