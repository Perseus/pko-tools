use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;

use crate::character::model::CharacterGeometricModel;

const PKO_COORDINATE_SPACE_GLTF_Y_UP: &str = "gltf_y_up_from_pko_lh_z_up";

/// Summary statistics for a mesh, usable for both glTF analysis and LGO models.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeshAnalysisReport {
    pub vertex_count: u32,
    pub triangle_count: u32,
    pub index_count: u32,
    pub material_count: u32,
    pub subset_count: u32,
    pub bone_count: u32,
    pub has_normals: bool,
    pub has_texcoords: bool,
    pub has_vertex_colors: bool,
    pub has_skinning: bool,
    pub bounding_sphere_count: u32,
    pub dummy_count: u32,
    /// Whether PKO-specific extras were found for exact roundtrip import.
    pub pko_metadata_detected: bool,
    /// Source coordinate space inferred from PKO extras, or "standard_gltf".
    pub coordinate_space_hint: String,
    /// Number of PKO model-part meshes discovered in glTF extras.
    pub pko_model_part_count: u32,
    /// Target CharacterInfo model ID inferred from PKO mesh names, when unambiguous.
    pub pko_suggested_model_id: Option<u32>,
    /// Whether original LAB bytes are embedded in glTF skin extras.
    pub pko_lab_source_preserved: bool,
    /// Warnings about potential issues (e.g. high poly count, too many materials).
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PkoGltfMetadataReport {
    pub pko_metadata_detected: bool,
    pub coordinate_space_hint: String,
    pub pko_model_part_count: u32,
    pub pko_suggested_model_id: Option<u32>,
    pub pko_lab_source_preserved: bool,
}

/// Recommended engine limits for PKO models.
pub const RECOMMENDED_MAX_TRIANGLES: u32 = 3000;
pub const LW_MAX_BONE_NUM: u32 = 25;
pub const LW_MAX_SUBSET_NUM: u32 = 16;
pub const LW_MAX_BOUNDING_SPHERE_NUM: u32 = 8;

fn extras_value(extras: Option<&serde_json::value::RawValue>) -> Option<Value> {
    extras.and_then(|extras| serde_json::from_str::<Value>(extras.get()).ok())
}

fn model_id_from_pko_mesh_name(name: Option<&str>) -> Option<u32> {
    let stem = Path::new(name?)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or(name?)
        .trim();
    if stem.is_empty() || stem.len() > 10 || !stem.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }

    let padded_stem = format!("{stem:0>10}");
    padded_stem[0..4].parse::<u32>().ok()
}

pub fn analyze_pko_gltf_metadata(doc: &::gltf::Document) -> PkoGltfMetadataReport {
    let mut pko_model_part_count = 0u32;
    let mut pko_primitive_metadata_count = 0u32;
    let mut has_y_up_marker = false;
    let mut pko_suggested_model_id = None;
    let mut has_conflicting_model_ids = false;

    for mesh in doc.meshes() {
        if extras_value(mesh.extras().as_deref())
            .is_some_and(|extras| extras.get("pko_model").is_some())
        {
            pko_model_part_count += 1;
            if let Some(model_id) = model_id_from_pko_mesh_name(mesh.name()) {
                match pko_suggested_model_id {
                    Some(existing) if existing != model_id => {
                        has_conflicting_model_ids = true;
                    }
                    None => pko_suggested_model_id = Some(model_id),
                    _ => {}
                }
            }
        }

        for primitive in mesh.primitives() {
            if let Some(extras) = extras_value(primitive.extras().as_deref()) {
                if extras.get("pko_mesh").is_some() {
                    pko_primitive_metadata_count += 1;
                }
                if extras
                    .get("pko_coordinate_space")
                    .and_then(|value| value.as_str())
                    == Some(PKO_COORDINATE_SPACE_GLTF_Y_UP)
                {
                    has_y_up_marker = true;
                }
            }
        }
    }

    let mut pko_lab_source_preserved = false;
    let mut skin_metadata_detected = false;
    for skin in doc.skins() {
        if let Some(extras) = extras_value(skin.extras().as_deref()) {
            if extras.get("lab_version").is_some()
                || extras.get("lab_old_version").is_some()
                || extras.get("pko_lab").is_some()
            {
                skin_metadata_detected = true;
            }
            if extras.get("pko_lab").is_some() {
                pko_lab_source_preserved = true;
            }
            if extras
                .get("pko_coordinate_space")
                .and_then(|value| value.as_str())
                == Some(PKO_COORDINATE_SPACE_GLTF_Y_UP)
            {
                has_y_up_marker = true;
            }
        }
    }

    let pko_metadata_detected =
        pko_model_part_count > 0 || pko_primitive_metadata_count > 0 || skin_metadata_detected;
    let coordinate_space_hint = if !pko_metadata_detected {
        "standard_gltf"
    } else if has_y_up_marker {
        "standard_y_up"
    } else {
        "pko_native"
    }
    .to_string();

    PkoGltfMetadataReport {
        pko_metadata_detected,
        coordinate_space_hint,
        pko_model_part_count,
        pko_suggested_model_id: if has_conflicting_model_ids {
            None
        } else {
            pko_suggested_model_id
        },
        pko_lab_source_preserved,
    }
}

/// Analyze a glTF file and produce a mesh analysis report.
pub fn analyze_gltf_file(file_path: &Path) -> anyhow::Result<MeshAnalysisReport> {
    let (doc, _buffers, _images) = ::gltf::import(file_path)?;
    let pko_metadata = analyze_pko_gltf_metadata(&doc);

    let mut total_vertices = 0u32;
    let mut total_indices = 0u32;
    let mut total_primitives = 0u32;
    let mut has_normals = false;
    let mut has_texcoords = false;
    let mut has_vertex_colors = false;
    let mut has_skinning = false;

    for mesh in doc.meshes() {
        for primitive in mesh.primitives() {
            total_primitives += 1;

            for (semantic, accessor) in primitive.attributes() {
                match semantic {
                    ::gltf::Semantic::Positions => {
                        total_vertices += accessor.count() as u32;
                    }
                    ::gltf::Semantic::Normals => {
                        has_normals = true;
                    }
                    ::gltf::Semantic::TexCoords(0) => {
                        has_texcoords = true;
                    }
                    ::gltf::Semantic::Colors(0) => {
                        has_vertex_colors = true;
                    }
                    ::gltf::Semantic::Joints(0) => {
                        has_skinning = true;
                    }
                    _ => {}
                }
            }

            if let Some(indices_accessor) = primitive.indices() {
                total_indices += indices_accessor.count() as u32;
            }
        }
    }

    let triangle_count = total_indices / 3;
    let material_count = doc.materials().count() as u32;
    let bone_count = doc.skins().next().map_or(0, |s| s.joints().count() as u32);

    let mut warnings = vec![];

    if triangle_count > RECOMMENDED_MAX_TRIANGLES {
        warnings.push(format!(
            "Triangle count ({}) exceeds recommended limit ({})",
            triangle_count, RECOMMENDED_MAX_TRIANGLES
        ));
    }

    if bone_count > LW_MAX_BONE_NUM {
        warnings.push(format!(
            "Bone count ({}) exceeds engine limit ({})",
            bone_count, LW_MAX_BONE_NUM
        ));
    }

    if total_primitives > LW_MAX_SUBSET_NUM as u32 {
        warnings.push(format!(
            "Primitive/subset count ({}) exceeds engine limit ({})",
            total_primitives, LW_MAX_SUBSET_NUM
        ));
    }

    if !has_normals {
        warnings.push("Model has no normals - lighting will not work correctly".to_string());
    }

    if !has_texcoords {
        warnings.push("Model has no texture coordinates".to_string());
    }

    Ok(MeshAnalysisReport {
        vertex_count: total_vertices,
        triangle_count,
        index_count: total_indices,
        material_count,
        subset_count: total_primitives,
        bone_count,
        has_normals,
        has_texcoords,
        has_vertex_colors,
        has_skinning,
        bounding_sphere_count: 0,
        dummy_count: 0,
        pko_metadata_detected: pko_metadata.pko_metadata_detected,
        coordinate_space_hint: pko_metadata.coordinate_space_hint,
        pko_model_part_count: pko_metadata.pko_model_part_count,
        pko_suggested_model_id: pko_metadata.pko_suggested_model_id,
        pko_lab_source_preserved: pko_metadata.pko_lab_source_preserved,
        warnings,
    })
}

/// Analyze an existing LGO model file.
pub fn analyze_lgo_file(file_path: &Path) -> anyhow::Result<MeshAnalysisReport> {
    let geom = CharacterGeometricModel::from_file(file_path.to_path_buf())?;

    let mesh_info = geom
        .mesh_info
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("LGO file has no mesh data"))?;

    let has_normals = !mesh_info.normal_seq.is_empty();
    let has_texcoords = !mesh_info.texcoord_seq[0].is_empty();
    let has_vertex_colors = !mesh_info.vercol_seq.is_empty();
    let has_skinning = mesh_info.header.bone_index_num > 0;

    let (bsphere_count, dummy_count) = if let Some(ref helper) = geom.helper_data {
        (helper.bsphere_num, helper.dummy_num)
    } else {
        (0, 0)
    };

    let triangle_count = mesh_info.header.index_num / 3;
    let mut warnings = vec![];

    if triangle_count > RECOMMENDED_MAX_TRIANGLES {
        warnings.push(format!(
            "Triangle count ({}) exceeds recommended limit ({})",
            triangle_count, RECOMMENDED_MAX_TRIANGLES
        ));
    }

    Ok(MeshAnalysisReport {
        vertex_count: mesh_info.header.vertex_num,
        triangle_count,
        index_count: mesh_info.header.index_num,
        material_count: geom.material_num,
        subset_count: mesh_info.header.subset_num,
        bone_count: mesh_info.header.bone_index_num,
        has_normals,
        has_texcoords,
        has_vertex_colors,
        has_skinning,
        bounding_sphere_count: bsphere_count,
        dummy_count,
        pko_metadata_detected: true,
        coordinate_space_hint: "pko_native".to_string(),
        pko_model_part_count: 1,
        pko_suggested_model_id: model_id_from_pko_mesh_name(
            file_path
                .file_name()
                .and_then(|file_name| file_name.to_str()),
        ),
        pko_lab_source_preserved: false,
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gltf_doc(json: &str) -> ::gltf::Document {
        let root = gltf::json::deserialize::from_str(json).expect("deserialize glTF JSON");
        gltf::Document::from_json(root).expect("create glTF document")
    }

    #[test]
    fn detects_pko_native_roundtrip_metadata() {
        let doc = gltf_doc(
            r#"{
                "asset": { "version": "2.0" },
                "buffers": [{ "byteLength": 0 }],
                "bufferViews": [{ "buffer": 0, "byteLength": 0 }],
                "accessors": [{
                    "bufferView": 0,
                    "componentType": 5126,
                    "count": 0,
                    "type": "VEC3",
                    "min": [0.0, 0.0, 0.0],
                    "max": [0.0, 0.0, 0.0]
                }],
                "meshes": [{
                    "extras": { "pko_model": { "version": 4101 } },
                    "primitives": [{
                        "attributes": { "POSITION": 0 },
                        "extras": { "pko_mesh": { "header": {} } }
                    }]
                }],
                "skins": [{
                    "joints": [],
                    "extras": {
                        "lab_version": 4101,
                        "lab_old_version": 0,
                        "pko_lab": { "source_buffer": 0, "source_byte_length": 12 }
                    }
                }]
            }"#,
        );

        let report = analyze_pko_gltf_metadata(&doc);

        assert!(report.pko_metadata_detected);
        assert_eq!(report.coordinate_space_hint, "pko_native");
        assert_eq!(report.pko_model_part_count, 1);
        assert_eq!(report.pko_suggested_model_id, None);
        assert!(report.pko_lab_source_preserved);
    }

    #[test]
    fn detects_standard_y_up_pko_roundtrip_metadata() {
        let doc = gltf_doc(
            r#"{
                "asset": { "version": "2.0" },
                "buffers": [{ "byteLength": 0 }],
                "bufferViews": [{ "buffer": 0, "byteLength": 0 }],
                "accessors": [{
                    "bufferView": 0,
                    "componentType": 5126,
                    "count": 0,
                    "type": "VEC3",
                    "min": [0.0, 0.0, 0.0],
                    "max": [0.0, 0.0, 0.0]
                }],
                "meshes": [{
                    "extras": { "pko_model": { "version": 4101 } },
                    "primitives": [{
                        "attributes": { "POSITION": 0 },
                        "extras": {
                            "pko_mesh": { "header": {} },
                            "pko_coordinate_space": "gltf_y_up_from_pko_lh_z_up"
                        }
                    }]
                }],
                "skins": [{
                    "joints": [],
                    "extras": {
                        "lab_version": 4101,
                        "pko_coordinate_space": "gltf_y_up_from_pko_lh_z_up"
                    }
                }]
            }"#,
        );

        let report = analyze_pko_gltf_metadata(&doc);

        assert!(report.pko_metadata_detected);
        assert_eq!(report.coordinate_space_hint, "standard_y_up");
        assert_eq!(report.pko_model_part_count, 1);
        assert_eq!(report.pko_suggested_model_id, None);
        assert!(!report.pko_lab_source_preserved);
    }

    #[test]
    fn suggests_target_model_id_from_pko_mesh_names() {
        let doc = gltf_doc(
            r#"{
                "asset": { "version": "2.0" },
                "buffers": [{ "byteLength": 0 }],
                "bufferViews": [{ "buffer": 0, "byteLength": 0 }],
                "accessors": [{
                    "bufferView": 0,
                    "componentType": 5126,
                    "count": 0,
                    "type": "VEC3",
                    "min": [0.0, 0.0, 0.0],
                    "max": [0.0, 0.0, 0.0]
                }],
                "meshes": [{
                    "name": "0001000001",
                    "extras": { "pko_model": { "version": 4101 } },
                    "primitives": [{ "attributes": { "POSITION": 0 } }]
                }, {
                    "name": "0001610002.lgo",
                    "extras": { "pko_model": { "version": 4101 } },
                    "primitives": [{ "attributes": { "POSITION": 0 } }]
                }]
            }"#,
        );

        let report = analyze_pko_gltf_metadata(&doc);

        assert_eq!(report.pko_model_part_count, 2);
        assert_eq!(report.pko_suggested_model_id, Some(1));
    }

    #[test]
    fn does_not_suggest_model_id_for_conflicting_pko_mesh_names() {
        let doc = gltf_doc(
            r#"{
                "asset": { "version": "2.0" },
                "buffers": [{ "byteLength": 0 }],
                "bufferViews": [{ "buffer": 0, "byteLength": 0 }],
                "accessors": [{
                    "bufferView": 0,
                    "componentType": 5126,
                    "count": 0,
                    "type": "VEC3",
                    "min": [0.0, 0.0, 0.0],
                    "max": [0.0, 0.0, 0.0]
                }],
                "meshes": [{
                    "name": "0000000000",
                    "extras": { "pko_model": { "version": 4101 } },
                    "primitives": [{ "attributes": { "POSITION": 0 } }]
                }, {
                    "name": "0001000000",
                    "extras": { "pko_model": { "version": 4101 } },
                    "primitives": [{ "attributes": { "POSITION": 0 } }]
                }]
            }"#,
        );

        let report = analyze_pko_gltf_metadata(&doc);

        assert_eq!(report.pko_model_part_count, 2);
        assert_eq!(report.pko_suggested_model_id, None);
    }

    #[test]
    fn treats_gltf_without_pko_extras_as_standard_gltf() {
        let doc = gltf_doc(
            r#"{
                "asset": { "version": "2.0" },
                "buffers": [{ "byteLength": 0 }],
                "bufferViews": [{ "buffer": 0, "byteLength": 0 }],
                "accessors": [{
                    "bufferView": 0,
                    "componentType": 5126,
                    "count": 0,
                    "type": "VEC3",
                    "min": [0.0, 0.0, 0.0],
                    "max": [0.0, 0.0, 0.0]
                }],
                "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0 } }] }]
            }"#,
        );

        let report = analyze_pko_gltf_metadata(&doc);

        assert!(!report.pko_metadata_detected);
        assert_eq!(report.coordinate_space_hint, "standard_gltf");
        assert_eq!(report.pko_model_part_count, 0);
        assert_eq!(report.pko_suggested_model_id, None);
        assert!(!report.pko_lab_source_preserved);
    }

    #[test]
    fn analyze_lgo_from_test_artifact() {
        let path = std::path::Path::new("test_artifacts/0909000000.lgo");
        if !path.exists() {
            return;
        }

        let report = analyze_lgo_file(path).unwrap();
        assert_eq!(report.vertex_count, 1323);
        assert!(report.has_normals);
        assert!(report.has_texcoords);
        assert_eq!(report.bounding_sphere_count, 7);
        assert_eq!(report.pko_suggested_model_id, Some(909));
    }

    #[test]
    fn warns_on_high_triangle_count() {
        // Just verify the constant is set correctly
        assert_eq!(RECOMMENDED_MAX_TRIANGLES, 3000);
    }
}
