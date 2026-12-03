use pko_tools_lib::character::Character;
use pko_tools_lib::math::coord_transform::CoordTransform;
use std::fs;
use std::path::Path;

#[path = "common/mod.rs"]
mod common;

fn imported_lgo_path<'a>(
    import_result: &'a pko_tools_lib::character::ImportResult,
    file_name: &str,
) -> &'a Path {
    import_result
        .mesh_files
        .iter()
        .find(|path| path.file_name().and_then(|name| name.to_str()) == Some(file_name))
        .unwrap_or_else(|| panic!("import result did not include {file_name}"))
        .as_path()
}

#[test]
fn black_dragon_standard_y_up_gltf_roundtrip_is_byte_identical() {
    let project_dir = common::known_good_fixture_path("0725.lab")
        .parent()
        .and_then(|known_good_dir| known_good_dir.parent())
        .expect("known_good fixture should have a parent project directory")
        .to_path_buf();
    let lab_path = common::known_good_fixture_path("0725.lab");
    let lgo_files = ["0725000000.lgo", "0725000001.lgo"];
    let lgo_paths: Vec<_> = lgo_files
        .iter()
        .map(|file_name| common::known_good_fixture_path(file_name))
        .collect();
    let ct = CoordTransform::new();

    let gltf_json = pko_tools_lib::character::build_character_gltf_json_from_files(
        &lab_path,
        &lgo_paths,
        &project_dir,
        Some(&ct),
    )
    .expect("Failed to export Black Dragon to standard Y-up glTF");

    assert!(
        gltf_json.contains("\"pko_coordinate_space\":\"gltf_y_up_from_pko_lh_z_up\""),
        "standard glTF export should preserve the coordinate-conversion marker"
    );

    let gltf_root: gltf::json::Root =
        serde_json::from_str(&gltf_json).expect("Failed to deserialize glTF root");
    let gltf_doc =
        gltf::json::deserialize::from_str(&gltf_json).expect("Failed to deserialize glTF document");
    let gltf_doc = gltf::Document::from_json(gltf_doc).expect("Failed to create glTF document");
    let buffers = common::decode_inline_buffers(&gltf_root);
    let images = common::decode_inline_images(&gltf_root);

    let temp_dir = std::env::temp_dir().join(format!(
        "pko_black_dragon_standard_y_up_roundtrip_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system time should be after unix epoch")
            .as_nanos()
    ));
    let import_dir = temp_dir.join("import");

    let import_result =
        Character::import_gltf_with_char_id_to_dir(gltf_doc, buffers, images, 725, &import_dir)
            .expect("Failed to import standard Y-up glTF");

    assert_eq!(import_result.mesh_count, lgo_files.len());
    common::assert_binary_files_equal(&lab_path, &import_result.animation_file);
    for (file_name, original_path) in lgo_files.iter().zip(lgo_paths.iter()) {
        common::assert_binary_files_equal(
            original_path,
            imported_lgo_path(&import_result, file_name),
        );
    }

    fs::remove_dir_all(&temp_dir).ok();
}
