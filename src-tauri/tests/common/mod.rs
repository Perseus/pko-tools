// Common test utilities and helpers
use base64::Engine;
use std::fs;
use std::path::{Path, PathBuf};

/// Load a known-good fixture file from test fixtures
pub fn known_good_fixture_path(filename: &str) -> PathBuf {
    let mut path = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    path.push("tests/fixtures/known_good");
    path.push(filename);

    assert!(path.exists(), "Test fixture not found: {}", path.display());
    path
}

/// Load a known-good LAB file from test fixtures
pub fn load_known_good_lab(filename: &str) -> PathBuf {
    known_good_fixture_path(filename)
}

/// Load a known-good LGO file from test fixtures
pub fn load_known_good_lgo(filename: &str) -> PathBuf {
    known_good_fixture_path(filename)
}

pub fn assert_binary_files_equal(original_path: impl AsRef<Path>, new_path: impl AsRef<Path>) {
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

pub fn decode_inline_buffers(root: &gltf::json::Root) -> Vec<gltf::buffer::Data> {
    root.buffers
        .iter()
        .filter_map(|buffer| buffer.uri.as_ref())
        .filter_map(|uri| uri.strip_prefix("data:application/octet-stream;base64,"))
        .map(|base64_data| {
            gltf::buffer::Data(
                base64::prelude::BASE64_STANDARD
                    .decode(base64_data)
                    .expect("Failed to decode embedded glTF buffer"),
            )
        })
        .collect()
}

pub fn decode_inline_images(root: &gltf::json::Root) -> Vec<gltf::image::Data> {
    root.images
        .iter()
        .filter_map(|image| image.uri.as_ref())
        .filter_map(|uri| uri.strip_prefix("data:image/png;base64,"))
        .map(|base64_data| {
            let decoded = base64::prelude::BASE64_STANDARD
                .decode(base64_data)
                .expect("Failed to decode embedded glTF image");
            let image = image::load_from_memory_with_format(&decoded, image::ImageFormat::Png)
                .expect("Failed to decode embedded PNG")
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

/// Load a test glTF file from fixtures
pub fn load_test_gltf(filename: &str) -> PathBuf {
    let mut path = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    path.push("tests/fixtures/gltf");
    path.push(filename);

    assert!(path.exists(), "Test glTF not found: {}", path.display());
    path
}

/// Load a known-good EFF file from test fixtures
pub fn load_known_good_eff(filename: &str) -> PathBuf {
    let mut path = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    path.push("tests/fixtures/known_good/effects");
    path.push(filename);

    assert!(path.exists(), "Test fixture not found: {}", path.display());
    path
}

/// Get list of all known-good EFF files
pub fn get_known_good_eff_files() -> Vec<PathBuf> {
    let mut path = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    path.push("tests/fixtures/known_good/effects");

    let mut eff_files = Vec::new();
    if let Ok(entries) = fs::read_dir(&path) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("eff") {
                eff_files.push(path);
            }
        }
    }

    eff_files.sort();
    eff_files
}

/// Print bone hierarchy for debugging
pub fn print_bone_hierarchy(bones: &[pko_tools_lib::animation::character::LwBoneBaseInfo]) {
    println!("\n=== Bone Hierarchy ===");
    for (i, bone) in bones.iter().enumerate() {
        let parent_name = if bone.parent_id == pko_tools_lib::animation::character::LW_INVALID_INDEX
        {
            "ROOT".to_string()
        } else {
            format!("'{}'", bones[bone.parent_id as usize].name)
        };

        println!(
            "[{}] '{}' (id={}, parent_id={} → {})",
            i, bone.name, bone.id, bone.parent_id, parent_name
        );
    }
}

/// Print bone index sequence mapping for debugging
pub fn print_bone_index_seq(
    bones: &[pko_tools_lib::animation::character::LwBoneBaseInfo],
    bone_index_seq: &[u32],
) {
    println!("\n=== Bone Index Mapping ===");
    println!(
        "Mesh has {} bones, LAB has {} bones",
        bone_index_seq.len(),
        bones.len()
    );

    for (mesh_idx, &lab_idx) in bone_index_seq.iter().enumerate() {
        if (lab_idx as usize) < bones.len() {
            let bone_name = &bones[lab_idx as usize].name;
            println!(
                "mesh_bone[{}] → LAB_bone[{}] '{}'",
                mesh_idx, lab_idx, bone_name
            );
        } else {
            println!(
                "mesh_bone[{}] → LAB_bone[{}] ❌ OUT OF BOUNDS (LAB has {} bones)",
                mesh_idx,
                lab_idx,
                bones.len()
            );
        }
    }
}

/// Get list of all known-good test files
pub fn get_known_good_lab_files() -> Vec<PathBuf> {
    let mut path = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    path.push("tests/fixtures/known_good");

    let mut lab_files = Vec::new();

    if let Ok(entries) = fs::read_dir(&path) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("lab") {
                lab_files.push(path);
            }
        }
    }

    lab_files.sort();
    lab_files
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_can_find_known_good_files() {
        let files = get_known_good_lab_files();
        assert!(
            !files.is_empty(),
            "Should have at least one known-good LAB file"
        );
        println!("Found {} known-good LAB files", files.len());
    }

    #[test]
    fn test_can_find_known_good_eff_files() {
        let files = get_known_good_eff_files();
        assert!(
            !files.is_empty(),
            "Should have at least one known-good EFF file"
        );
        println!("Found {} known-good EFF files", files.len());
    }
}
