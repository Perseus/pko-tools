//! Stage generated PKO character assets for runtime-client verification.
//!
//! Usage:
//!   cargo run --example character_roundtrip_stage -- <client_dir> <output_dir> --char-id <id>

use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use base64::Engine;
use pko_tools_lib::character::{info::parse_character_table, Character};

fn main() -> Result<()> {
    let args = parse_args()?;
    let client_dir = args.client_dir;
    let output_dir = args.output_dir;

    if !client_dir.exists() {
        bail!("client dir does not exist: {}", client_dir.display());
    }

    let characters = parse_character_table(&client_dir).with_context(|| {
        format!(
            "failed to parse CharacterInfo.txt under {}",
            client_dir.display()
        )
    })?;
    let character = characters
        .iter()
        .find(|character| character.id == args.character_id)
        .with_context(|| format!("CharacterInfo row {} was not found", args.character_id))?;

    std::fs::create_dir_all(&output_dir)
        .with_context(|| format!("failed to create output dir {}", output_dir.display()))?;

    let gltf_json = character
        .get_gltf_json(&client_dir, None)
        .with_context(|| format!("failed to export character {} to glTF", args.character_id))?;
    let gltf_path = output_dir.join(format!("character-{}.gltf", args.character_id));
    std::fs::write(&gltf_path, &gltf_json)
        .with_context(|| format!("failed to write {}", gltf_path.display()))?;

    let gltf_root: gltf::json::Root =
        serde_json::from_str(&gltf_json).context("failed to deserialize exported glTF root")?;
    let gltf_doc =
        gltf::json::deserialize::from_str(&gltf_json).context("failed to parse glTF JSON")?;
    let gltf_doc = gltf::Document::from_json(gltf_doc).context("failed to build glTF document")?;

    let import_root = output_dir
        .join("pko-tools")
        .join("imports")
        .join("character");
    let import_result = Character::import_gltf_with_char_id_to_dir(
        gltf_doc,
        decode_inline_buffers(&gltf_root)?,
        decode_inline_images(&gltf_root)?,
        character.model as u32,
        &import_root,
    )
    .with_context(|| {
        format!(
            "failed to import generated glTF for character {} as model {}",
            args.character_id, character.model
        )
    })?;

    println!("character_id={}", args.character_id);
    println!("model_id={}", character.model);
    println!("gltf={}", gltf_path.display());
    println!("import_root={}", import_result.import_dir.display());
    println!("lab={}", import_result.animation_file.display());
    for mesh_file in &import_result.mesh_files {
        println!("lgo={}", mesh_file.display());
    }
    for texture_file in &import_result.texture_files {
        println!("texture={}", texture_file.display());
    }

    Ok(())
}

struct Args {
    client_dir: PathBuf,
    output_dir: PathBuf,
    character_id: u32,
}

fn parse_args() -> Result<Args> {
    let mut args = std::env::args().skip(1);
    let client_dir = args
        .next()
        .map(PathBuf::from)
        .context("usage: character_roundtrip_stage <client_dir> <output_dir> --char-id <id>")?;
    let output_dir = args
        .next()
        .map(PathBuf::from)
        .context("usage: character_roundtrip_stage <client_dir> <output_dir> --char-id <id>")?;

    let mut character_id = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--char-id" => {
                let id = args
                    .next()
                    .context("--char-id requires a numeric value")?
                    .parse()
                    .context("--char-id must be a number")?;
                character_id = Some(id);
            }
            _ => bail!("unknown argument: {arg}"),
        }
    }

    Ok(Args {
        client_dir,
        output_dir,
        character_id: character_id.context("--char-id is required")?,
    })
}

fn decode_inline_buffers(root: &gltf::json::Root) -> Result<Vec<gltf::buffer::Data>> {
    root.buffers
        .iter()
        .filter_map(|buffer| buffer.uri.as_ref())
        .filter_map(|uri| uri.strip_prefix("data:application/octet-stream;base64,"))
        .map(|base64_data| {
            base64::prelude::BASE64_STANDARD
                .decode(base64_data)
                .map(gltf::buffer::Data)
                .context("failed to decode embedded glTF buffer")
        })
        .collect()
}

fn decode_inline_images(root: &gltf::json::Root) -> Result<Vec<gltf::image::Data>> {
    root.images
        .iter()
        .filter_map(|image| image.uri.as_ref())
        .filter_map(|uri| uri.strip_prefix("data:image/png;base64,"))
        .map(|base64_data| decode_inline_png(base64_data))
        .collect()
}

fn decode_inline_png(base64_data: &str) -> Result<gltf::image::Data> {
    let decoded = base64::prelude::BASE64_STANDARD
        .decode(base64_data)
        .context("failed to decode embedded PNG")?;
    let image = image::load_from_memory_with_format(&decoded, image::ImageFormat::Png)
        .context("failed to parse embedded PNG")?
        .to_rgb8();
    let (width, height) = image.dimensions();

    Ok(gltf::image::Data {
        pixels: image.into_raw(),
        format: gltf::image::Format::R8G8B8,
        width,
        height,
    })
}

#[allow(dead_code)]
fn assert_path_exists(path: &Path) -> Result<()> {
    if path.exists() {
        Ok(())
    } else {
        bail!("path does not exist: {}", path.display())
    }
}
