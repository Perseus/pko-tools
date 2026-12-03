pub mod commands;

use std::path::Path;

use crate::{character::info::parse_character_table, client_paths};

const MAX_CLIENT_CHARACTER_PARTS: usize = 5;

/// Check if a model ID (Framework Number) is already in use in CharacterInfo.txt.
pub fn is_model_id_available(project_dir: &Path, model_id: u32) -> anyhow::Result<bool> {
    for character in parse_character_table(project_dir)? {
        if character.model as u32 == model_id {
            return Ok(false);
        }
    }

    Ok(true)
}

/// Find the next available model ID (Framework Number) by scanning CharacterInfo.txt.
pub fn get_next_available_model_id(project_dir: &Path) -> anyhow::Result<u32> {
    let mut max_model_id: u32 = 0;

    for character in parse_character_table(project_dir)? {
        let model = character.model as u32;
        if model > max_model_id {
            max_model_id = model;
        }
    }

    Ok(max_model_id + 1)
}

/// Find the next available character ID by scanning CharacterInfo.txt.
fn get_next_character_id(project_dir: &Path) -> anyhow::Result<u32> {
    let mut max_id: u32 = 0;

    for character in parse_character_table(project_dir)? {
        if character.id > max_id {
            max_id = character.id;
        }
    }

    Ok(max_id + 1)
}

/// Append a new character entry to CharacterInfo.txt.
///
/// Creates a minimal entry with the given model_id and name.
/// The entry uses default values for most fields - the user can
/// customize via the game's data editor tools.
pub fn register_character(project_dir: &Path, model_id: u32, name: &str) -> anyhow::Result<u32> {
    register_character_with_mesh_count(project_dir, model_id, name, 1)
}

/// Append a new character entry to CharacterInfo.txt with enough enabled part
/// fields for all imported mesh files.
pub fn register_character_with_mesh_count(
    project_dir: &Path,
    model_id: u32,
    name: &str,
    mesh_count: usize,
) -> anyhow::Result<u32> {
    if mesh_count == 0 {
        anyhow::bail!("Imported character must have at least one mesh");
    }
    if mesh_count > MAX_CLIENT_CHARACTER_PARTS {
        anyhow::bail!(
            "Imported character has {} meshes, but this PKO client loads at most {} character parts",
            mesh_count,
            MAX_CLIENT_CHARACTER_PARTS
        );
    }

    let char_info_path = client_paths::table_file(project_dir, "CharacterInfo.txt");

    if !char_info_path.exists() {
        return Err(anyhow::anyhow!("CharacterInfo.txt not found"));
    }

    // Check model ID is available
    if !is_model_id_available(project_dir, model_id)? {
        return Err(anyhow::anyhow!("Model ID {} is already in use", model_id));
    }

    let character_id = get_next_character_id(project_dir)?;

    // Build a tab-separated line matching the CharacterInfo.txt format.
    // Fields: ID, Name, IconName, ModelType, CtrlType, Model, SuitID, SuitNum,
    //         Part0-7, FeffID, EeffID, EffActionID, Shadow, ActionID,
    //         then 131 remaining fields (all 0s for defaults).
    let mut fields: Vec<String> = Vec::with_capacity(154);
    fields.push(character_id.to_string()); // ID
    fields.push(name.to_string()); // Name
    fields.push(String::new()); // IconName
    fields.push("4".to_string()); // ModelType (4 = NPC-like)
    fields.push("1".to_string()); // CtrlType
    fields.push(model_id.to_string()); // Model (Framework Number)
    fields.push("0".to_string()); // SuitID
    fields.push("1".to_string()); // SuitNum
    for part_index in 0..8 {
        fields.push(if part_index < mesh_count {
            "1".to_string()
        } else {
            "0".to_string()
        });
    }
    fields.push("0,0".to_string()); // FeffID
    fields.push("0".to_string()); // EeffID
    fields.push("0".to_string()); // EffActionID
    fields.push("0".to_string()); // Shadow
    fields.push("1".to_string()); // ActionID

    // Fill remaining fields with zeros to match expected column count
    while fields.len() < 154 {
        fields.push("0".to_string());
    }

    let line = fields.join("\t");

    // Append to file
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(&char_info_path)?;
    writeln!(file, "{}", line)?;

    Ok(character_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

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

    fn project_with_character_info() -> tempfile::TempDir {
        let project = tempfile::tempdir().unwrap();
        let table_dir = project.path().join("scripts").join("table");
        fs::create_dir_all(&table_dir).unwrap();
        fs::write(
            table_dir.join("CharacterInfo.txt"),
            format!("{}\n", minimal_character_info_row(7, 100)),
        )
        .unwrap();
        project
    }

    #[test]
    fn model_id_check_nonexistent_dir() {
        let result = is_model_id_available(Path::new("/nonexistent/path"), 100);
        assert!(result.is_err());
    }

    #[test]
    fn register_character_enables_one_mesh_part_by_default() {
        let project = project_with_character_info();

        let character_id = register_character(project.path(), 3001, "Imported Single").unwrap();
        let characters = parse_character_table(project.path()).unwrap();
        let character = characters
            .iter()
            .find(|character| character.id == character_id)
            .unwrap();

        assert_eq!(character_id, 8);
        assert_eq!(character.name, "Imported Single");
        assert_eq!(character.model, 3001);
        assert_eq!(character.suit_id, 0);
        assert_eq!(character.suit_num, 1);
        assert_eq!(character.mesh_part_0, 1);
        assert_eq!(character.mesh_part_1, 0);
        assert_eq!(character.mesh_part_7, 0);
    }

    #[test]
    fn register_character_with_mesh_count_enables_all_imported_parts() {
        let project = project_with_character_info();

        let character_id =
            register_character_with_mesh_count(project.path(), 3001, "Imported Multi", 5).unwrap();
        let characters = parse_character_table(project.path()).unwrap();
        let character = characters
            .iter()
            .find(|character| character.id == character_id)
            .unwrap();

        assert_eq!(character.model, 3001);
        assert_eq!(character.mesh_part_0, 1);
        assert_eq!(character.mesh_part_1, 1);
        assert_eq!(character.mesh_part_2, 1);
        assert_eq!(character.mesh_part_3, 1);
        assert_eq!(character.mesh_part_4, 1);
        assert_eq!(character.mesh_part_5, 0);
        assert_eq!(character.mesh_part_6, 0);
        assert_eq!(character.mesh_part_7, 0);
    }

    #[test]
    fn register_character_rejects_unsupported_mesh_counts() {
        let project = project_with_character_info();

        let empty_error =
            register_character_with_mesh_count(project.path(), 3001, "Empty", 0).unwrap_err();
        assert!(empty_error.to_string().contains("at least one mesh"));

        let client_part_error =
            register_character_with_mesh_count(project.path(), 3001, "Too Many", 6).unwrap_err();
        assert!(client_part_error
            .to_string()
            .contains("at most 5 character parts"));

        let too_many_error =
            register_character_with_mesh_count(project.path(), 3001, "Too Many", 9).unwrap_err();
        assert!(too_many_error
            .to_string()
            .contains("at most 5 character parts"));
    }
}
