use base64::Engine;
use pko_tools_lib::animation::lab_loader::load_lab;
use pko_tools_lib::character::info::parse_character_table;
use pko_tools_lib::character::{model::CharacterGeometricModel, Character};
use pko_tools_lib::math::coord_transform::CoordTransform;
use pko_tools_lib::registration::register_character_with_mesh_count;
use std::fs;
use std::path::{Path, PathBuf};

fn fixture_path(file_name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("known_good")
        .join(file_name)
}

fn assert_binary_files_equal(original_path: impl AsRef<Path>, new_path: impl AsRef<Path>) {
    let original_bytes = fs::read(original_path.as_ref()).expect("Failed to read original bytes");
    let new_bytes = fs::read(new_path.as_ref()).expect("Failed to read new bytes");

    if original_bytes == new_bytes {
        return;
    }

    let min_len = original_bytes.len().min(new_bytes.len());
    let mut diff_count = original_bytes.len().abs_diff(new_bytes.len());
    let mut first_diff = None;
    for i in 0..min_len {
        if original_bytes[i] != new_bytes[i] {
            diff_count += 1;
            first_diff.get_or_insert((i, original_bytes[i], new_bytes[i]));
        }
    }

    if let Some((offset, original, new)) = first_diff {
        panic!(
            "files differ by {diff_count} bytes; first diff at 0x{offset:08X}: 0x{original:02X} != 0x{new:02X}"
        );
    }

    panic!(
        "files differ in length: original={} new={}",
        original_bytes.len(),
        new_bytes.len()
    );
}

fn fixed_cstr_file_name(bytes: &[u8; 64]) -> Option<String> {
    let end = bytes
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(bytes.len());
    let name = String::from_utf8_lossy(&bytes[..end]).trim().to_string();
    if name.is_empty() {
        return None;
    }

    Path::new(&name)
        .file_name()
        .map(|file_name| file_name.to_string_lossy().to_string())
}

fn decode_buffers(gltf_root: &gltf::json::Root) -> Vec<gltf::buffer::Data> {
    gltf_root
        .buffers
        .iter()
        .filter_map(|buffer| buffer.uri.as_ref())
        .filter_map(|uri| uri.strip_prefix("data:application/octet-stream;base64,"))
        .map(|base64_data| {
            gltf::buffer::Data(
                base64::prelude::BASE64_STANDARD
                    .decode(base64_data)
                    .expect("Failed to decode base64 buffer"),
            )
        })
        .collect()
}

fn decode_images(gltf_root: &gltf::json::Root) -> Vec<gltf::image::Data> {
    gltf_root
        .images
        .iter()
        .filter_map(|image| image.uri.as_ref())
        .filter_map(|uri| uri.strip_prefix("data:image/png;base64,"))
        .map(|base64_data| {
            let decoded = base64::prelude::BASE64_STANDARD
                .decode(base64_data)
                .expect("Failed to decode base64 image");
            let image = image::load_from_memory_with_format(&decoded, image::ImageFormat::Png)
                .expect("Failed to decode PNG")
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

fn minimal_character_info_row(id: u32, model_id: u32) -> String {
    let mut fields = Vec::new();
    fields.push(id.to_string());
    fields.push(format!("Existing_{id}"));
    fields.push(String::new());
    fields.push("4".to_string());
    fields.push("1".to_string());
    fields.push(model_id.to_string());
    fields.push("0".to_string());
    fields.push("1".to_string());
    fields.push("1".to_string());
    for _ in 0..7 {
        fields.push("0".to_string());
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

fn copy_imported_character_files_to_client(
    import_result: &pko_tools_lib::character::ImportResult,
    client_dir: &Path,
) {
    let animation_dir = client_dir.join("animation");
    let model_dir = client_dir.join("model").join("character");
    let texture_dir = client_dir.join("texture").join("character");
    fs::create_dir_all(&animation_dir).expect("Failed to create client animation dir");
    fs::create_dir_all(&model_dir).expect("Failed to create client model dir");
    fs::create_dir_all(&texture_dir).expect("Failed to create client texture dir");

    fs::copy(
        &import_result.animation_file,
        animation_dir.join(import_result.animation_file.file_name().unwrap()),
    )
    .expect("Failed to copy imported LAB into client");

    for mesh_file in &import_result.mesh_files {
        fs::copy(mesh_file, model_dir.join(mesh_file.file_name().unwrap()))
            .expect("Failed to copy imported LGO into client");
    }

    for texture_file in &import_result.texture_files {
        fs::copy(
            texture_file,
            texture_dir.join(texture_file.file_name().unwrap()),
        )
        .expect("Failed to copy imported texture into client");
    }
}

fn roundtrip_group(
    group_name: &str,
    lab_file: &str,
    lgo_files: &[&str],
    ct: Option<&CoordTransform>,
) {
    println!("\nRound-tripping {group_name}: {lab_file} + {lgo_files:?}");

    let test_dir = fixture_path("").parent().unwrap().to_path_buf();
    let fixture_project_dir = test_dir.parent().unwrap().to_path_buf();
    let client_project_dir = PathBuf::from(r"E:\gamedev\mp-client-source\Client\client");
    let client_project_dir_exists = client_project_dir.exists();
    let project_dir = if client_project_dir_exists {
        client_project_dir.as_path()
    } else {
        fixture_project_dir.as_path()
    };
    let lab_path = fixture_path(lab_file);
    let original_lab = load_lab(&lab_path).expect("Failed to parse source LAB");
    let original_lgos: Vec<_> = lgo_files
        .iter()
        .map(|file_name| {
            CharacterGeometricModel::from_file(fixture_path(file_name))
                .unwrap_or_else(|error| panic!("Failed to parse source LGO {file_name}: {error}"))
        })
        .collect();

    let mut fields_to_aggregate = pko_tools_lib::character::GLTFFieldsToAggregate {
        buffer: vec![],
        buffer_view: vec![],
        accessor: vec![],
        image: vec![],
        texture: vec![],
        material: vec![],
        sampler: vec![],
        animation: vec![],
        skin: vec![],
        nodes: vec![],
    };

    let meshes: Vec<gltf::json::Mesh> = original_lgos
        .iter()
        .zip(lgo_files.iter())
        .map(|(model, file_name)| {
            let primitive = model
                .get_gltf_mesh_primitive(project_dir, &mut fields_to_aggregate, ct)
                .unwrap_or_else(|error| panic!("Failed to export {file_name} to glTF: {error}"));
            gltf::json::Mesh {
                name: Some(
                    file_name
                        .strip_suffix(".lgo")
                        .expect("LGO fixture should end in .lgo")
                        .to_string(),
                ),
                primitives: vec![primitive],
                weights: None,
                extensions: None,
                extras: model.pko_metadata_extras(),
            }
        })
        .collect();

    let mesh_count = meshes.len();
    let (skin, nodes) =
        original_lab.to_gltf_skin_and_nodes_multi(&mut fields_to_aggregate, mesh_count, ct);
    fields_to_aggregate.skin.push(skin);
    fields_to_aggregate.nodes.extend(nodes);

    let helpers: Vec<Vec<gltf::json::Node>> = original_lgos
        .iter()
        .enumerate()
        .map(|(mesh_index, model)| model.get_gltf_helper_nodes_for_mesh(mesh_index, ct))
        .collect();
    let total_helper_nodes: usize = helpers.iter().map(Vec::len).sum();
    for helper_nodes in helpers {
        fields_to_aggregate.nodes.extend(helper_nodes);
    }

    original_lab.to_gltf_animations_and_sampler(&mut fields_to_aggregate, ct);

    let mut scene_nodes = vec![gltf::json::Index::new(0)];
    let skinned_mesh_start_idx = fields_to_aggregate.nodes.len() - total_helper_nodes - mesh_count;
    for i in 0..mesh_count {
        scene_nodes.push(gltf::json::Index::new((skinned_mesh_start_idx + i) as u32));
    }
    let helper_start_index = fields_to_aggregate.nodes.len() - total_helper_nodes;
    for i in helper_start_index..fields_to_aggregate.nodes.len() {
        scene_nodes.push(gltf::json::Index::new(i as u32));
    }

    let gltf_root = gltf::json::Root {
        accessors: fields_to_aggregate.accessor,
        animations: fields_to_aggregate.animation,
        asset: gltf::json::Asset {
            generator: Some("pko-tools".to_string()),
            version: "2.0".to_string(),
            ..Default::default()
        },
        buffers: fields_to_aggregate.buffer,
        buffer_views: fields_to_aggregate.buffer_view,
        images: fields_to_aggregate.image,
        materials: fields_to_aggregate.material,
        meshes,
        nodes: fields_to_aggregate.nodes,
        samplers: fields_to_aggregate.sampler,
        scene: Some(gltf::json::Index::new(0)),
        scenes: vec![gltf::json::Scene {
            nodes: scene_nodes,
            name: Some("DefaultScene".to_string()),
            extensions: None,
            extras: None,
        }],
        skins: fields_to_aggregate.skin,
        textures: fields_to_aggregate.texture,
        ..Default::default()
    };

    let source_textures_available = !gltf_root.images.is_empty();
    if client_project_dir_exists {
        assert!(
            source_textures_available,
            "player fixture export should embed textures from the provided PKO client tree"
        );
    }
    let gltf_json = serde_json::to_string(&gltf_root).expect("Failed to serialize glTF");
    if ct.is_some() {
        assert!(
            gltf_json.contains("\"pko_coordinate_space\":\"gltf_y_up_from_pko_lh_z_up\""),
            "standard Y-up player export should mark PKO coordinate conversion"
        );
    }
    let gltf_doc =
        gltf::json::deserialize::from_str(&gltf_json).expect("Failed to deserialize glTF JSON");
    let gltf_doc = gltf::Document::from_json(gltf_doc).expect("Failed to create glTF document");
    let buffers = decode_buffers(&gltf_root);
    let images = decode_images(&gltf_root);

    let model_id = lab_file
        .strip_suffix(".lab")
        .expect("LAB fixture should end in .lab")
        .parse::<u32>()
        .expect("LAB fixture should have a numeric stem");
    let temp_dir = std::env::temp_dir().join(format!(
        "pko_player_roundtrip_{}_{}_{}",
        group_name,
        if ct.is_some() { "standard_y_up" } else { "raw" },
        std::process::id()
    ));
    let import_dir = temp_dir.join("import");
    fs::create_dir_all(&import_dir).expect("Failed to create temp import dir");

    let import_result = Character::import_gltf_with_char_id_to_dir(
        gltf_doc,
        buffers,
        images,
        model_id,
        &import_dir,
    )
    .unwrap_or_else(|error| panic!("Failed to import {group_name} to files: {error}"));

    assert_eq!(import_result.mesh_count, mesh_count);
    assert_eq!(import_result.mesh_files.len(), lgo_files.len());
    assert_eq!(
        import_result
            .animation_file
            .file_name()
            .and_then(|file_name| file_name.to_str()),
        Some(lab_file)
    );
    assert_binary_files_equal(&lab_path, &import_result.animation_file);

    let model_character_dir = import_dir.join("model").join("character");
    for (file_name, new_lgo_path) in lgo_files.iter().zip(import_result.mesh_files.iter()) {
        assert!(
            new_lgo_path.starts_with(&model_character_dir),
            "character LGO output should stay under {}: {}",
            model_character_dir.display(),
            new_lgo_path.display()
        );
        assert_eq!(
            new_lgo_path
                .file_name()
                .and_then(|file_name| file_name.to_str()),
            Some(*file_name)
        );
        CharacterGeometricModel::from_file(new_lgo_path.clone())
            .unwrap_or_else(|error| panic!("Failed to re-read {file_name}: {error}"));
        assert_binary_files_equal(fixture_path(file_name), new_lgo_path);
    }

    if source_textures_available {
        let texture_dir = import_dir.join("texture").join("character");
        assert!(
            !import_result.texture_files.is_empty(),
            "import should write texture files referenced by player character LGOs"
        );
        for texture_file in &import_result.texture_files {
            assert!(
                texture_file.starts_with(&texture_dir),
                "texture output should stay under {}: {}",
                texture_dir.display(),
                texture_file.display()
            );
            assert!(texture_file.exists(), "texture output should exist");
        }

        for new_lgo_path in &import_result.mesh_files {
            let model =
                CharacterGeometricModel::from_file(new_lgo_path.clone()).unwrap_or_else(|error| {
                    panic!(
                        "Failed to inspect imported LGO texture refs {}: {error}",
                        new_lgo_path.display()
                    )
                });
            if let Some(materials) = model.material_seq.as_ref() {
                for material in materials {
                    for texture in &material.tex_seq {
                        if let Some(texture_file_name) = fixed_cstr_file_name(&texture.file_name) {
                            assert!(
                                texture_dir.join(&texture_file_name).exists(),
                                "imported LGO {} references missing texture {}",
                                new_lgo_path.display(),
                                texture_file_name
                            );
                        }
                    }
                }
            }
        }
    }

    let preview_json = pko_tools_lib::character::build_character_gltf_json_from_files(
        &import_result.animation_file,
        &import_result.mesh_files,
        &import_dir,
        ct,
    )
    .unwrap_or_else(|error| panic!("Failed to build imported preview for {group_name}: {error}"));
    let preview_root: gltf::json::Root =
        serde_json::from_str(&preview_json).expect("Preview glTF should be valid JSON");
    assert_eq!(preview_root.meshes.len(), mesh_count);

    fs::remove_dir_all(&temp_dir).ok();
}

fn player_character_fixture_groups(
) -> &'static [(&'static str, &'static str, &'static [&'static str])] {
    &[
        (
            "character_1_lance",
            "0000.lab",
            &[
                "0000000000.lgo",
                "0000000001.lgo",
                "0000000002.lgo",
                "0000000003.lgo",
                "0000000004.lgo",
            ],
        ),
        (
            "character_2_phyllis",
            "0001.lab",
            &[
                "0000010000.lgo",
                "0000010001.lgo",
                "0000010002.lgo",
                "0000010003.lgo",
                "0000010004.lgo",
            ],
        ),
        (
            "character_3_carsise",
            "0002.lab",
            &[
                "0000020000.lgo",
                "0000020001.lgo",
                "0000020002.lgo",
                "0000020003.lgo",
                "0000020004.lgo",
            ],
        ),
        (
            "character_4_ami",
            "0003.lab",
            &[
                "0000030000.lgo",
                "0000030001.lgo",
                "0000031001.lgo",
                "0000031002.lgo",
                "0000031003.lgo",
                "0000031004.lgo",
            ],
        ),
    ]
}

#[test]
fn golden_client_main_character_rows_resolve_iteminfo_equipment_parts() {
    let client_project_dir = PathBuf::from(r"E:\gamedev\mp-client-source\Client\client");
    if !client_project_dir.exists() {
        eprintln!(
            "Golden client path missing, skipping: {}",
            client_project_dir.display()
        );
        return;
    }

    let expected_parts = [
        (
            1,
            [
                "0000000001",
                "0000000000",
                "0000610002",
                "0000610003",
                "0000610004",
            ],
        ),
        (
            2,
            [
                "0001000001",
                "0001000000",
                "0001610002",
                "0001610003",
                "0001610004",
            ],
        ),
        (
            3,
            [
                "0002000001",
                "0002000000",
                "0002610002",
                "0002610003",
                "0002610004",
            ],
        ),
        (
            4,
            [
                "0003610001",
                "0003000000",
                "0003610002",
                "0003610003",
                "0003610004",
            ],
        ),
    ];

    let characters = parse_character_table(&client_project_dir)
        .expect("Golden client CharacterInfo.txt should parse");
    let ct = CoordTransform::new();
    for (character_id, expected_model_parts) in expected_parts {
        let character = characters
            .iter()
            .find(|character| character.id == character_id)
            .unwrap_or_else(|| panic!("CharacterInfo row {character_id} should exist"));
        let metadata = character
            .get_metadata(&client_project_dir)
            .unwrap_or_else(|error| panic!("Character {character_id} metadata failed: {error}"));
        let expected_model_parts: Vec<String> = expected_model_parts
            .iter()
            .map(|part| part.to_string())
            .collect();
        assert_eq!(metadata.model_parts, expected_model_parts);

        let gltf = character
            .get_gltf_json(&client_project_dir, Some(&ct))
            .unwrap_or_else(|error| panic!("Character {character_id} glTF export failed: {error}"));
        let root: gltf::json::Root =
            serde_json::from_str(&gltf).expect("Exported main-character glTF should be valid JSON");
        assert_eq!(root.meshes.len(), expected_model_parts.len());
        assert!(
            gltf.contains("\"pko_coordinate_space\":\"gltf_y_up_from_pko_lh_z_up\""),
            "main-character export should mark PKO-to-glTF coordinate conversion"
        );
    }
}

fn roundtrip_golden_client_main_character_rows_from_characterinfo(ct: Option<&CoordTransform>) {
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

    for character_id in 1..=4 {
        let character = characters
            .iter()
            .find(|character| character.id == character_id)
            .unwrap_or_else(|| panic!("CharacterInfo row {character_id} should exist"));
        let metadata = character
            .get_metadata(&client_project_dir)
            .unwrap_or_else(|error| panic!("Character {character_id} metadata failed: {error}"));
        let gltf = character
            .get_gltf_json(&client_project_dir, ct)
            .unwrap_or_else(|error| panic!("Character {character_id} glTF export failed: {error}"));
        if ct.is_some() {
            assert!(
                gltf.contains("\"pko_coordinate_space\":\"gltf_y_up_from_pko_lh_z_up\""),
                "standard Y-up CharacterInfo row {character_id} export should mark coordinate conversion"
            );
        }
        let gltf_root: gltf::json::Root =
            serde_json::from_str(&gltf).expect("Exported glTF should be valid JSON");
        let gltf_doc =
            gltf::json::deserialize::from_str(&gltf).expect("Failed to deserialize glTF JSON");
        let gltf_doc = gltf::Document::from_json(gltf_doc).expect("Failed to create glTF document");
        let buffers = decode_buffers(&gltf_root);
        let images = decode_images(&gltf_root);

        let temp_dir = tempfile::tempdir().expect("Failed to create temp import dir");
        let import_result = Character::import_gltf_with_char_id_to_dir(
            gltf_doc,
            buffers,
            images,
            character.model as u32,
            temp_dir.path(),
        )
        .unwrap_or_else(|error| {
            panic!("Failed to import CharacterInfo row {character_id} glTF: {error}")
        });

        let original_lab = client_project_dir
            .join("animation")
            .join(format!("{:0>4}.lab", character.model));
        assert_binary_files_equal(&original_lab, &import_result.animation_file);

        let expected_lgo_names: Vec<_> = metadata
            .model_parts
            .iter()
            .map(|part| format!("{part}.lgo"))
            .collect();
        let actual_lgo_names: Vec<_> = import_result
            .mesh_files
            .iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().to_string())
            .collect();
        assert_eq!(
            actual_lgo_names, expected_lgo_names,
            "CharacterInfo row {character_id} should preserve the exact client LGO filenames"
        );

        for (part, imported_lgo) in metadata.model_parts.iter().zip(&import_result.mesh_files) {
            let original_lgo = client_project_dir
                .join("model")
                .join("character")
                .join(format!("{part}.lgo"));
            assert_binary_files_equal(&original_lgo, imported_lgo);
        }
    }
}

#[test]
fn golden_client_main_character_rows_roundtrip_byte_identical_from_characterinfo() {
    roundtrip_golden_client_main_character_rows_from_characterinfo(None);
}

#[test]
fn golden_client_main_character_rows_standard_y_up_roundtrip_byte_identical_from_characterinfo() {
    let ct = CoordTransform::new();
    roundtrip_golden_client_main_character_rows_from_characterinfo(Some(&ct));
}

#[test]
fn player_character_fixture_groups_roundtrip_byte_identical() {
    for (group_name, lab_file, lgo_files) in player_character_fixture_groups() {
        roundtrip_group(group_name, lab_file, lgo_files, None);
    }
}

#[test]
fn character_1_lance_fixture_group_roundtrip_byte_identical() {
    let (group_name, lab_file, lgo_files) = player_character_fixture_groups()[0];
    roundtrip_group(group_name, lab_file, lgo_files, None);
}

#[test]
fn character_1_lance_standard_y_up_fixture_group_roundtrip_byte_identical() {
    let ct = CoordTransform::new();
    let (group_name, lab_file, lgo_files) = player_character_fixture_groups()[0];
    roundtrip_group(group_name, lab_file, lgo_files, Some(&ct));
}

#[test]
fn character_2_phyllis_fixture_group_roundtrip_byte_identical() {
    let (group_name, lab_file, lgo_files) = player_character_fixture_groups()[1];
    roundtrip_group(group_name, lab_file, lgo_files, None);
}

#[test]
fn character_2_phyllis_standard_y_up_fixture_group_roundtrip_byte_identical() {
    let ct = CoordTransform::new();
    let (group_name, lab_file, lgo_files) = player_character_fixture_groups()[1];
    roundtrip_group(group_name, lab_file, lgo_files, Some(&ct));
}

#[test]
fn character_3_carsise_fixture_group_roundtrip_byte_identical() {
    let (group_name, lab_file, lgo_files) = player_character_fixture_groups()[2];
    roundtrip_group(group_name, lab_file, lgo_files, None);
}

#[test]
fn character_3_carsise_standard_y_up_fixture_group_roundtrip_byte_identical() {
    let ct = CoordTransform::new();
    let (group_name, lab_file, lgo_files) = player_character_fixture_groups()[2];
    roundtrip_group(group_name, lab_file, lgo_files, Some(&ct));
}

#[test]
fn character_4_ami_fixture_group_roundtrip_byte_identical() {
    let (group_name, lab_file, lgo_files) = player_character_fixture_groups()[3];
    roundtrip_group(group_name, lab_file, lgo_files, None);
}

#[test]
fn character_4_ami_standard_y_up_fixture_group_roundtrip_byte_identical() {
    let ct = CoordTransform::new();
    let (group_name, lab_file, lgo_files) = player_character_fixture_groups()[3];
    roundtrip_group(group_name, lab_file, lgo_files, Some(&ct));
}

#[test]
fn standard_y_up_player_character_fixture_groups_roundtrip_byte_identical() {
    let ct = CoordTransform::new();
    for (group_name, lab_file, lgo_files) in player_character_fixture_groups() {
        roundtrip_group(group_name, lab_file, lgo_files, Some(&ct));
    }
}

#[test]
fn gltf_import_writes_every_primitive_when_one_mesh_has_multiple_primitives() {
    let source_lab_path = fixture_path("0088.lab");
    let source_lgo_paths = vec![fixture_path("0088000000.lgo")];
    let fixture_project_dir = fixture_path("")
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();

    let gltf_json = pko_tools_lib::character::build_character_gltf_json_from_files(
        &source_lab_path,
        &source_lgo_paths,
        &fixture_project_dir,
        None,
    )
    .expect("Failed to export source character to glTF");
    let mut gltf_root: gltf::json::Root =
        serde_json::from_str(&gltf_json).expect("Exported glTF should be valid JSON");
    let duplicated_primitive = gltf_root.meshes[0].primitives[0].clone();
    gltf_root.meshes[0].primitives.push(duplicated_primitive);

    let gltf_json = serde_json::to_string(&gltf_root).expect("Failed to serialize glTF");
    let gltf_doc =
        gltf::json::deserialize::from_str(&gltf_json).expect("Failed to deserialize glTF JSON");
    let gltf_doc = gltf::Document::from_json(gltf_doc).expect("Failed to create glTF document");
    let buffers = decode_buffers(&gltf_root);
    let images = decode_images(&gltf_root);

    let temp_dir = tempfile::tempdir().expect("Failed to create temp import dir");
    let target_model_id = 901;
    let import_result = Character::import_gltf_with_char_id_to_dir(
        gltf_doc,
        buffers,
        images,
        target_model_id,
        temp_dir.path(),
    )
    .expect("Failed to import multi-primitive glTF");

    assert_eq!(import_result.mesh_count, 2);
    let actual_lgo_names: Vec<_> = import_result
        .mesh_files
        .iter()
        .map(|path| path.file_name().unwrap().to_string_lossy().to_string())
        .collect();
    assert_eq!(
        actual_lgo_names,
        vec!["0901000000.lgo".to_string(), "0901000001.lgo".to_string()]
    );
    for imported_lgo in &import_result.mesh_files {
        CharacterGeometricModel::from_file(imported_lgo.clone()).unwrap_or_else(|error| {
            panic!(
                "Imported primitive LGO should parse {}: {error}",
                imported_lgo.display()
            )
        });
    }
}

#[test]
fn animationless_skinned_gltf_import_writes_rest_pose_character_files() {
    let fixture = fixture_path("1.gltf");
    let gltf_json = fs::read_to_string(&fixture).expect("Failed to read skinned glTF fixture");
    let mut gltf_root: gltf::json::Root =
        serde_json::from_str(&gltf_json).expect("Fixture glTF should be valid JSON");
    gltf_root.animations.clear();
    if let Some(skin) = gltf_root.skins.first_mut() {
        skin.extras = None;
    }

    let gltf_json = serde_json::to_string(&gltf_root).expect("Failed to serialize glTF");
    let gltf_doc =
        gltf::json::deserialize::from_str(&gltf_json).expect("Failed to deserialize glTF JSON");
    let gltf_doc = gltf::Document::from_json(gltf_doc).expect("Failed to create glTF document");
    let buffers = decode_buffers(&gltf_root);
    let images = decode_images(&gltf_root);

    let temp_dir = tempfile::tempdir().expect("Failed to create temp import dir");
    let target_model_id = 902;
    let import_result = Character::import_gltf_with_char_id_to_dir(
        gltf_doc,
        buffers,
        images,
        target_model_id,
        temp_dir.path(),
    )
    .expect("Animationless skinned glTF should import as rest-pose character files");

    assert_eq!(import_result.mesh_count, 5);
    assert_eq!(import_result.mesh_files.len(), 5);
    assert_eq!(import_result.texture_files.len(), 5);

    let lab = load_lab(&import_result.animation_file).expect("Imported LAB should parse");
    assert_eq!(lab.header.frame_num, 1);
    assert!(lab.key_seq.iter().all(|key| {
        key.pos_seq
            .as_ref()
            .is_some_and(|positions| positions.len() == 1)
            && key
                .quat_seq
                .as_ref()
                .is_some_and(|rotations| rotations.len() == 1)
    }));

    let actual_lgo_names: Vec<_> = import_result
        .mesh_files
        .iter()
        .map(|path| path.file_name().unwrap().to_string_lossy().to_string())
        .collect();
    assert_eq!(
        actual_lgo_names,
        vec![
            "0902000000.lgo".to_string(),
            "0902000001.lgo".to_string(),
            "0902000002.lgo".to_string(),
            "0902000003.lgo".to_string(),
            "0902000004.lgo".to_string(),
        ]
    );
    for imported_lgo in &import_result.mesh_files {
        CharacterGeometricModel::from_file(imported_lgo.clone()).unwrap_or_else(|error| {
            panic!(
                "Imported rest-pose LGO should parse {}: {error}",
                imported_lgo.display()
            )
        });
    }
    for texture_file in &import_result.texture_files {
        assert!(
            texture_file.exists(),
            "Imported texture should exist: {}",
            texture_file.display()
        );
    }
}

#[test]
fn custom_model_import_registers_and_reloads_five_part_player_character() {
    let source_lgo_files = [
        "0000010000.lgo",
        "0000010001.lgo",
        "0000010002.lgo",
        "0000010003.lgo",
        "0000010004.lgo",
    ];
    let source_lab_path = fixture_path("0001.lab");
    let source_lgo_paths: Vec<_> = source_lgo_files
        .iter()
        .map(|file_name| fixture_path(file_name))
        .collect();
    let client_project_dir = PathBuf::from(r"E:\gamedev\mp-client-source\Client\client");
    let fixture_project_dir = fixture_path("")
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();
    let texture_project_dir = if client_project_dir.exists() {
        client_project_dir.as_path()
    } else {
        fixture_project_dir.as_path()
    };

    let gltf_json = pko_tools_lib::character::build_character_gltf_json_from_files(
        &source_lab_path,
        &source_lgo_paths,
        texture_project_dir,
        None,
    )
    .expect("Failed to export source player character to glTF");
    let gltf_root: gltf::json::Root =
        serde_json::from_str(&gltf_json).expect("Exported glTF should be valid JSON");
    let gltf_doc =
        gltf::json::deserialize::from_str(&gltf_json).expect("Failed to deserialize glTF JSON");
    let gltf_doc = gltf::Document::from_json(gltf_doc).expect("Failed to create glTF document");
    let buffers = decode_buffers(&gltf_root);
    let images = decode_images(&gltf_root);

    let temp_dir = tempfile::tempdir().expect("Failed to create temp client dir");
    let import_dir = temp_dir.path().join("staging");
    let target_model_id = 900;
    let import_result = Character::import_gltf_with_char_id_to_dir(
        gltf_doc,
        buffers,
        images,
        target_model_id,
        &import_dir,
    )
    .expect("Failed to import player glTF as custom model");

    let expected_lgo_names: Vec<_> = (0..source_lgo_files.len())
        .map(|part| format!("{:0>10}.lgo", target_model_id * 1_000_000 + part as u32))
        .collect();
    let actual_lgo_names: Vec<_> = import_result
        .mesh_files
        .iter()
        .map(|path| path.file_name().unwrap().to_string_lossy().to_string())
        .collect();
    assert_eq!(actual_lgo_names, expected_lgo_names);
    assert_eq!(
        import_result
            .animation_file
            .file_name()
            .and_then(|name| name.to_str()),
        Some("0900.lab")
    );

    let table_dir = temp_dir.path().join("scripts").join("table");
    fs::create_dir_all(&table_dir).expect("Failed to create table dir");
    fs::write(
        table_dir.join("CharacterInfo.txt"),
        format!("{}\n", minimal_character_info_row(1, 100)),
    )
    .expect("Failed to write CharacterInfo fixture");
    copy_imported_character_files_to_client(&import_result, temp_dir.path());

    let character_id = register_character_with_mesh_count(
        temp_dir.path(),
        target_model_id,
        "Imported Phyllis",
        source_lgo_files.len(),
    )
    .expect("Failed to register imported character");
    let characters = parse_character_table(temp_dir.path()).expect("Failed to parse CharacterInfo");
    let character = characters
        .into_iter()
        .find(|character| character.id == character_id)
        .expect("Registered character should be present");
    assert_eq!(character.model, target_model_id as u16);
    assert_eq!(character.mesh_part_0, 1);
    assert_eq!(character.mesh_part_1, 1);
    assert_eq!(character.mesh_part_2, 1);
    assert_eq!(character.mesh_part_3, 1);
    assert_eq!(character.mesh_part_4, 1);
    assert_eq!(character.mesh_part_5, 0);

    let metadata = character
        .get_metadata(temp_dir.path())
        .expect("Registered custom character should resolve imported LAB/LGO files");
    let expected_model_parts: Vec<_> = expected_lgo_names
        .iter()
        .map(|name| name.trim_end_matches(".lgo").to_string())
        .collect();
    assert_eq!(metadata.model_parts, expected_model_parts);
    assert_eq!(metadata.animation_id, target_model_id as u16);

    let reloaded_gltf = character
        .get_gltf_json(temp_dir.path(), None)
        .expect("Registered custom character should reload as glTF");
    let reloaded_root: gltf::json::Root =
        serde_json::from_str(&reloaded_gltf).expect("Reloaded glTF should be valid JSON");
    assert_eq!(reloaded_root.meshes.len(), source_lgo_files.len());
}
