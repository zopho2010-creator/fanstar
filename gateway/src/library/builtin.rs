//! The skills everybody has from the start. They come with the program and are nowhere in the database.
use std::sync::LazyLock;

use base64::{Engine, engine::general_purpose::STANDARD};
use fan_protocol::kit::{SKILL, SkillFile, front, skill_hash};
use serde_json::json;
use sqlx::types::Json;

use super::Ability;

const SKILLS: [&str; 3] = [
    include_str!("../../library/skills/code-review/SKILL.md"),
    include_str!("../../library/skills/refactor/SKILL.md"),
    include_str!("../../library/skills/testing/SKILL.md"),
];

pub fn skill_of(text: &str) -> Vec<SkillFile> {
    vec![SkillFile { path: SKILL.into(), data: STANDARD.encode(text) }]
}

pub static ABILITIES: LazyLock<Vec<Ability>> = LazyLock::new(|| {
    let ability = |text: &&str| {
        let text = text.replace("\r\n", "\n");
        let (head, files) = (front(&text), skill_of(&text));
        let word = |name: &str| head.get(name).cloned().unwrap_or_default();
        Ability {
            id: format!("ab_{}", word("name")),
            kind: "skill".into(),
            name: word("name"),
            about: word("description"),
            license: word("license"),
            looks: true,
            hash: skill_hash(&files),
            body: Json(json!({"files": files})),
        }
    };
    SKILLS.iter().map(ability).collect()
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn they_say_what_they_are() {
        assert_eq!(ABILITIES.len(), SKILLS.len());
        assert!(ABILITIES.iter().all(|a| !a.name.is_empty() && !a.about.is_empty() && !a.license.is_empty()));
    }
}
