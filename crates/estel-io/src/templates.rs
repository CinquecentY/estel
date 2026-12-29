//! `.story/templates.yaml`: the story's Canon types, as a list.

use serde::{Deserialize, Serialize};

use crate::manifest::Extra;

/// One Canon type. Keys Estel does not know are kept.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Template {
    pub id: String,
    pub name: String,
    /// The folder under `canon/` its entries live in.
    pub folder: String,
    /// The name of the theme colour the type is drawn in.
    pub colour: String,
    #[serde(flatten)]
    pub extra: Extra,
}

/// The five types a new story starts with.
pub fn starter_templates() -> Vec<Template> {
    [
        ("character", "Character", "Characters", "canon-character"),
        ("location", "Location", "Locations", "canon-location"),
        ("item", "Item", "Items", "canon-item"),
        ("lore", "Lore", "Lore", "canon-lore"),
        ("faction", "Faction", "Factions", "canon-faction"),
    ]
    .into_iter()
    .map(|(id, name, folder, colour)| Template {
        id: id.to_owned(),
        name: name.to_owned(),
        folder: folder.to_owned(),
        colour: colour.to_owned(),
        extra: Extra::new(),
    })
    .collect()
}

/// The list as YAML.
pub fn to_yaml(templates: &[Template]) -> Result<String, String> {
    serde_saphyr::to_string(&templates).map_err(|error| error.to_string())
}

/// Reads the list.
pub fn parse(text: &str) -> Result<Vec<Template>, String> {
    serde_saphyr::from_str(text).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_five_starter_types_have_their_folders() {
        let folders: Vec<String> = starter_templates().into_iter().map(|t| t.folder).collect();
        assert_eq!(
            folders,
            ["Characters", "Locations", "Items", "Lore", "Factions"]
        );
    }

    #[test]
    fn unknown_keys_survive_a_write() {
        let text = "- id: character\n  name: Character\n  folder: Characters\n  colour: canon-character\n  fields: [age, eyes]\n  ai_visibility: hidden\n";
        let read = parse(text).unwrap();
        assert_eq!(read[0].extra["fields"], json!(["age", "eyes"]));
        let again = parse(&to_yaml(&read).unwrap()).unwrap();
        assert_eq!(again, read);
    }

    #[test]
    fn the_starter_list_reads_back_as_written() {
        let list = starter_templates();
        assert_eq!(parse(&to_yaml(&list).unwrap()).unwrap(), list);
    }
}
