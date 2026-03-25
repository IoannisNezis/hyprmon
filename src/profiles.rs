use crate::monitor::Monitor;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    pub monitors: Vec<Monitor>,
}

fn profiles_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("hyprmon")
        .join("profiles")
}

/// List all saved profile names.
pub async fn list_profiles() -> Vec<String> {
    let dir = profiles_dir();
    let mut names = Vec::new();
    if let Ok(mut entries) = tokio::fs::read_dir(&dir).await {
        while let Ok(Some(entry)) = entries.next_entry().await {
            let path = entry.path();
            if path.extension().is_some_and(|e| e == "json") {
                if let Some(stem) = path.file_stem() {
                    names.push(stem.to_string_lossy().to_string());
                }
            }
        }
    }
    names.sort();
    names
}

/// Load a profile by name.
pub async fn load_profile(name: String) -> Result<Profile, String> {
    let path = profiles_dir().join(format!("{name}.json"));
    let data = tokio::fs::read_to_string(&path)
        .await
        .map_err(|e| format!("Failed to read profile: {e}"))?;
    serde_json::from_str(&data).map_err(|e| format!("Failed to parse profile: {e}"))
}

/// Save a profile.
pub async fn save_profile(profile: Profile) -> Result<(), String> {
    let dir = profiles_dir();
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|e| format!("Failed to create profiles dir: {e}"))?;
    let path = dir.join(format!("{}.json", profile.name));
    let json =
        serde_json::to_string_pretty(&profile).map_err(|e| format!("Serialize error: {e}"))?;
    tokio::fs::write(&path, json)
        .await
        .map_err(|e| format!("Failed to write profile: {e}"))
}

/// Delete a profile by name.
pub async fn delete_profile(name: String) -> Result<(), String> {
    let path = profiles_dir().join(format!("{name}.json"));
    tokio::fs::remove_file(&path)
        .await
        .map_err(|e| format!("Failed to delete profile: {e}"))
}
