// Learn more about Tauri commands at https://tauri.app/develop/calling-rust/

#[path = "../gen/kaitai/mod.rs"]
#[allow(
    unused_imports,
    non_snake_case,
    non_camel_case_types,
    irrefutable_let_patterns,
    unused_comparisons,
    dead_code,
    clippy::all
)]
pub(crate) mod kaitai_gen;

pub mod animation;
mod broadcast;
pub mod character;
pub mod client_paths;
mod d3d;
mod db;
pub mod decompiler;
pub mod effect;
pub mod effect_v2;
pub mod forge_glow;
pub mod item;
pub mod map;
pub mod math;
pub mod mesh_processing;
mod preferences;
mod projects;
pub mod registration;
pub mod retarget;
pub mod string_set;
pub mod text_encoding;
pub mod texture_pipeline;
pub mod validation;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tauri::Manager;

pub struct AppState {
    current_project: Option<projects::project::Project>,
    preferences: preferences::Preferences,
    /// Cache of glTF JSON strings keyed by (project_id, character_id).
    pub character_gltf_cache: Mutex<HashMap<(uuid::Uuid, u32), String>>,
    /// Cache of parsed/enriched map placement records keyed by (project_id, map_name).
    pub map_placement_cache:
        Mutex<HashMap<map::workbench::MapPlacementCacheKey, Arc<Vec<map::MapPlacementRecord>>>>,
    /// Cache of parsed map terrain keyed by source file identity.
    pub map_workbench_cache:
        Mutex<HashMap<map::workbench::ParsedMapCacheKey, Arc<map::terrain::ParsedMap>>>,
    /// Cache of parsed AreaSet metadata keyed by source file identity.
    pub map_area_set_cache: Mutex<
        HashMap<map::workbench::AreaSetCacheKey, Arc<HashMap<u32, map::area_set::AreaDefinition>>>,
    >,
    /// Cache of spatial placement indices keyed by (project_id, map_name).
    pub map_placement_spatial_cache: Mutex<
        HashMap<map::workbench::MapPlacementCacheKey, Arc<map::workbench::PlacementSpatialIndex>>,
    >,
    /// Cache of terrain texture samplers keyed by map and TerrainInfo source identity.
    pub map_texture_sampler_cache: Mutex<
        HashMap<
            map::texture::TerrainTextureSamplerCacheKey,
            Option<Arc<map::texture::TerrainTextureSampler>>,
        >,
    >,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let _guard = sentry::init((
        "https://c65ca12b93355ab81e41e8345ffc6e45@o1079101.ingest.us.sentry.io/4508793088901120",
        sentry::ClientOptions {
            release: sentry::release_name!(),
            ..Default::default()
        },
    ));

    let mut builder = tauri::Builder::default()
        .plugin(tauri_plugin_sql::Builder::new().build())
        .plugin(tauri_plugin_dialog::init());

    #[cfg(feature = "mcp")]
    {
        builder = builder.plugin(tauri_plugin_mcp_bridge::init());
    }

    builder
        .setup(|app| {
            let _ = projects::commands::init_directories();
            let preferences = preferences::Preferences::new();
            let mut state = AppState {
                current_project: None,
                preferences,
                character_gltf_cache: Mutex::new(HashMap::new()),
                map_placement_cache: Mutex::new(HashMap::new()),
                map_workbench_cache: Mutex::new(HashMap::new()),
                map_area_set_cache: Mutex::new(HashMap::new()),
                map_placement_spatial_cache: Mutex::new(HashMap::new()),
                map_texture_sampler_cache: Mutex::new(HashMap::new()),
            };

            if let Some(current_project_id) = &state.preferences.get_current_project() {
                if let Ok(current_project_id) = uuid::Uuid::parse_str(current_project_id) {
                    if let Ok(current_project) =
                        projects::project::Project::get_project(current_project_id)
                    {
                        state.current_project = Some(current_project);
                    }
                }
            }

            app.manage(state);
            Ok(())
        })
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            projects::commands::get_projects_list,
            projects::commands::get_current_project,
            projects::commands::select_project,
            projects::commands::create_project,
            projects::commands::get_animation_files,
            character::commands::get_character_list,
            character::commands::load_character,
            character::commands::export_to_gltf,
            character::commands::import_character_from_gltf,
            character::commands::install_imported_character_files,
            character::commands::check_imported_character_client_compatibility,
            character::commands::load_character_import_preview,
            character::commands::get_character_metadata_cmd,
            character::commands::invalidate_character_cache,
            character::commands::get_character_actions,
            effect::commands::list_effects,
            effect::commands::load_effect,
            effect::commands::save_effect,
            effect::commands::load_texture_bytes,
            effect::commands::decode_texture,
            effect::commands::save_particles,
            effect::commands::load_particles,
            effect::commands::list_texture_files,
            effect::commands::load_path_file,
            effect::commands::load_effect_model,
            effect::commands::load_par_file,
            effect::commands::list_par_files,
            effect_v2::commands::effect_v2_ping,
            effect_v2::commands::load_magic_single_table,
            effect_v2::commands::load_magic_group_table,
            item::commands::get_item_list,
            item::commands::load_item_model,
            item::commands::get_item_lit_info,
            item::commands::load_lit_texture_bytes,
            item::commands::get_refine_effects,
            item::commands::get_item_metadata,
            item::commands::export_item_to_gltf,
            item::commands::import_item_from_gltf,
            item::commands::load_model_preview,
            item::commands::get_forge_effect_preview,
            item::commands::trace_forge_combination,
            forge_glow::commands::resolve_forge_glow_recipe,
            forge_glow::commands::list_forge_glow_gems,
            forge_glow::commands::create_forge_glow_draft,
            forge_glow::commands::list_forge_glow_drafts,
            forge_glow::commands::load_forge_glow_draft,
            forge_glow::commands::save_forge_glow_draft,
            forge_glow::commands::delete_forge_glow_draft,
            forge_glow::commands::export_forge_glow_package,
            item::commands::get_item_category_availability,
            item::commands::decompile_item_refine_info,
            item::commands::decompile_item_refine_effect_info,
            item::commands::decompile_scene_effect_info,
            item::commands::decompile_stone_info,
            item::commands::add_glow_overlay,
            item::commands::export_item,
            item::commands::rotate_item,
            item::commands::rescale_item,
            item::commands::create_workbench,
            item::commands::load_workbench,
            item::commands::save_workbench,
            item::commands::list_workbenches,
            item::commands::delete_workbench,
            item::commands::update_dummies,
            item::commands::generate_item_info_entry,
            item::commands::register_item,
            mesh_processing::commands::analyze_mesh,
            mesh_processing::commands::analyze_mesh_scale,
            texture_pipeline::commands::preview_texture_conversion,
            validation::commands::validate_model_for_import,
            registration::commands::check_model_id_available,
            registration::commands::get_next_available_model_id,
            registration::commands::register_imported_character,
            retarget::commands::analyze_external_model,
            retarget::commands::auto_map_bones_cmd,
            retarget::commands::apply_bone_mapping,
            retarget::commands::validate_bone_mapping,
            map::commands::get_map_list,
            map::commands::get_scene_effect_list,
            map::commands::get_terrain_texture_catalog,
            map::commands::get_terrain_texture_preview,
            map::commands::get_map_placement_summary,
            map::commands::query_map_placements,
            map::commands::get_map_workbench_manifest,
            map::unity::import_map_into_unity,
            map::unity::playtest_unity_map,
            map::commands::get_map_overview,
            map::commands::get_map_chunk,
            map::commands::inspect_map_tile,
            map::commands::get_map_tile_texture_preview,
            map::commands::query_map_placements_in_bounds,
            map::commands::query_map_rbo_records_in_bounds,
            map::commands::export_map_edits,
            map::commands::apply_map_edit_client_package,
            map::commands::restore_map_edit_client_backup,
            map::commands::export_map_tile_edits,
            map::commands::export_map_placement_edits,
            map::commands::get_building_list,
            map::commands::load_building_model,
            map::commands::get_building_scene_info,
            map::commands::export_building_to_gltf,
            map::commands::get_building_metadata,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
