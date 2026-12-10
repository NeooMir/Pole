pub mod engine;
pub mod ipc;

pub use engine::PluginEngine;

use crate::ui::keybindings::Shortcut;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

fn default_version() -> String {
    "1.0.0".to_string()
}

fn default_author() -> String {
    "Неизвестный автор".to_string()
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PluginKeybindingSpec {
    pub id: String,
    #[serde(default)]
    pub title: String,
    pub shortcut: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snippet: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub python_snippet: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub console_exec: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ide_command: Option<String>,
    #[serde(default = "default_true")]
    pub emit_event: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginMetadata {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default = "default_author")]
    pub author: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keybindings: Vec<PluginKeybindingSpec>,
}

impl PluginMetadata {
    pub fn from_json(json: &str) -> Option<Self> {
        let mut meta: PluginMetadata = serde_json::from_str(json).ok()?;
        if meta.id.trim().is_empty() {
            return None;
        }
        if meta.name.trim().is_empty() {
            meta.name = meta.id.clone();
        }
        Some(meta)
    }

    pub fn to_json(&self) -> String {
        let mut s = serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".to_string());
        s.push('\n');
        s
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RegisteredPluginKeybinding {
    pub plugin_id: String,
    pub spec: PluginKeybindingSpec,
    pub is_dynamic: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PluginKeybindingEvent {
    pub plugin_id: String,
    pub id: String,
    pub shortcut: String,
    pub timestamp_ms: u64,
}

#[derive(Default)]
pub struct PluginKeybindingRegistry {
    bindings: Vec<RegisteredPluginKeybinding>,
    events: HashMap<String, Vec<PluginKeybindingEvent>>,
}

static KB_REGISTRY: OnceLock<Mutex<PluginKeybindingRegistry>> = OnceLock::new();

impl PluginKeybindingRegistry {
    pub fn global() -> &'static Mutex<PluginKeybindingRegistry> {
        KB_REGISTRY.get_or_init(|| Mutex::new(PluginKeybindingRegistry::default()))
    }

    pub fn override_config_key(plugin_id: &str, binding_id: &str) -> String {
        format!("plugin.{}.{}", plugin_id.trim(), binding_id.trim())
    }

    pub fn register(
        plugin_id: &str,
        mut spec: PluginKeybindingSpec,
        is_dynamic: bool,
    ) -> Result<Shortcut, String> {
        let pid = plugin_id.trim();
        let bid = spec.id.trim();
        if pid.is_empty() {
            return Err("Plugin id cannot be empty".to_string());
        }
        if bid.is_empty() {
            return Err("Keybinding id cannot be empty".to_string());
        }
        let parsed = Shortcut::from_config_string(&spec.shortcut).ok_or_else(|| {
            format!(
                "Invalid shortcut '{}' for keybinding '{}.{}'",
                spec.shortcut, pid, bid
            )
        })?;
        spec.id = bid.to_string();
        if spec.title.trim().is_empty() {
            spec.title = spec.id.clone();
        }
        spec.shortcut = parsed.to_config_string();

        let mut reg = Self::global().lock().unwrap();
        if let Some(existing) = reg
            .bindings
            .iter_mut()
            .find(|b| b.plugin_id == pid && b.spec.id == spec.id)
        {
            existing.spec = spec;
            existing.is_dynamic = is_dynamic;
        } else {
            reg.bindings.push(RegisteredPluginKeybinding {
                plugin_id: pid.to_string(),
                spec,
                is_dynamic,
            });
        }
        Ok(parsed)
    }

    pub fn unregister(plugin_id: &str, binding_id: &str) -> bool {
        let mut reg = Self::global().lock().unwrap();
        let before = reg.bindings.len();
        reg.bindings
            .retain(|b| !(b.plugin_id == plugin_id.trim() && b.spec.id == binding_id.trim()));
        reg.bindings.len() != before
    }

    pub fn clear_plugin(plugin_id: &str, dynamic_only: bool) -> usize {
        let pid = plugin_id.trim();
        let mut reg = Self::global().lock().unwrap();
        let before = reg.bindings.len();
        reg.bindings.retain(|b| {
            if b.plugin_id != pid {
                return true;
            }
            if dynamic_only {
                !b.is_dynamic
            } else {
                false
            }
        });
        if !dynamic_only {
            reg.events.remove(pid);
        }
        before - reg.bindings.len()
    }

    pub fn sync_manifest_bindings(plugins: &[PluginMetadata]) {
        let mut reg = Self::global().lock().unwrap();
        // Keep dynamic bindings only for plugins that are still enabled
        let enabled_ids: std::collections::HashSet<&str> = plugins
            .iter()
            .filter(|p| p.enabled)
            .map(|p| p.id.as_str())
            .collect();
        reg.bindings
            .retain(|b| b.is_dynamic && enabled_ids.contains(b.plugin_id.as_str()));

        for meta in plugins {
            if !meta.enabled {
                continue;
            }
            for raw_spec in &meta.keybindings {
                let bid = raw_spec.id.trim();
                if bid.is_empty() {
                    continue;
                }
                if let Some(parsed) = Shortcut::from_config_string(&raw_spec.shortcut) {
                    let mut spec = raw_spec.clone();
                    spec.id = bid.to_string();
                    if spec.title.trim().is_empty() {
                        spec.title = spec.id.clone();
                    }
                    spec.shortcut = parsed.to_config_string();
                    // Do not overwrite a dynamic binding with the same id
                    let already_dynamic = reg
                        .bindings
                        .iter()
                        .any(|b| b.plugin_id == meta.id && b.spec.id == spec.id && b.is_dynamic);
                    if !already_dynamic {
                        reg.bindings.push(RegisteredPluginKeybinding {
                            plugin_id: meta.id.clone(),
                            spec,
                            is_dynamic: false,
                        });
                    }
                }
            }
        }
    }

    pub fn list_all() -> Vec<RegisteredPluginKeybinding> {
        Self::global().lock().unwrap().bindings.clone()
    }

    pub fn list_for_plugin(plugin_id: &str) -> Vec<RegisteredPluginKeybinding> {
        let pid = plugin_id.trim();
        Self::global()
            .lock()
            .unwrap()
            .bindings
            .iter()
            .filter(|b| b.plugin_id == pid)
            .cloned()
            .collect()
    }

    pub fn push_event(plugin_id: &str, binding_id: &str, shortcut: &str) {
        let pid = plugin_id.trim().to_string();
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let ev = PluginKeybindingEvent {
            plugin_id: pid.clone(),
            id: binding_id.to_string(),
            shortcut: shortcut.to_string(),
            timestamp_ms: ts,
        };
        let mut reg = Self::global().lock().unwrap();
        let queue = reg.events.entry(pid).or_default();
        if queue.len() >= 256 {
            queue.remove(0);
        }
        queue.push(ev);
    }

    pub fn poll_events(plugin_id: &str) -> Vec<PluginKeybindingEvent> {
        let pid = plugin_id.trim();
        let mut reg = Self::global().lock().unwrap();
        reg.events.remove(pid).unwrap_or_default()
    }
}

pub struct PluginManager;

impl PluginManager {
    pub fn plugins_dir() -> PathBuf {
        PluginEngine::plugins_dir()
    }

    pub fn list_plugins() -> Vec<PluginMetadata> {
        let engine = PluginEngine::global().lock().unwrap();
        engine.list_plugins()
    }

    pub fn install_plug_file(file_path: &Path) -> Result<PluginMetadata, String> {
        let mut engine = PluginEngine::global().lock().unwrap();
        engine.install_plugin(file_path)
    }

    pub fn set_plugin_enabled(id: &str, enabled: bool) -> Result<(), String> {
        let mut engine = PluginEngine::global().lock().unwrap();
        engine.set_plugin_enabled(id, enabled)
    }

    pub fn delete_plugin(id: &str) -> Result<(), String> {
        let mut engine = PluginEngine::global().lock().unwrap();
        engine.delete_plugin(id)
    }

    pub fn launch_plugin(id: &str) -> Result<(), String> {
        let mut engine = PluginEngine::global().lock().unwrap();
        engine.launch_plugin(id)
    }
}
