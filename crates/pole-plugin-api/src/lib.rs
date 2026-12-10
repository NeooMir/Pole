use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;
use thiserror::Error;

#[cfg(unix)]
use std::os::unix::net::UnixStream;

#[derive(Error, Debug)]
pub enum PolePluginError {
    #[error("Socket not found at {0}. Make sure Pole IDE is running.")]
    SocketNotFound(PathBuf),
    #[error("I/O error during communication with Pole: {0}")]
    Io(#[from] std::io::Error),
    #[error("Serialization / Deserialization JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Pole IPC error: {0}")]
    Pole(String),
    #[error("Robot crashed: {0}")]
    RobotCrashed(String),
}

/// Robot state received from Pole IDE
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RobotState {
    pub status: String,
    pub x: usize,
    pub y: usize,
    pub is_painted: bool,
    pub crashed: bool,
    pub wall_up: bool,
    pub wall_down: bool,
    pub wall_left: bool,
    pub wall_right: bool,
    #[serde(default)]
    pub message: Option<String>,
}

impl RobotState {
    pub fn is_clean(&self) -> bool {
        !self.is_painted
    }
}

/// Turtle state received from Pole IDE
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TurtleState {
    pub status: String,
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(default)]
    pub angle: f64,
    #[serde(default)]
    pub pen: bool,
    #[serde(default)]
    pub message: Option<String>,
}

/// Generic IPC response structure
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GenericResponse {
    pub status: String,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub input: Option<String>,
}

/// Request builder for creating a plugin keybinding in Pole IDE
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginKeybindingRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin_id: Option<String>,
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub shortcut: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snippet: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub python_snippet: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub console_exec: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ide_command: Option<String>,
    pub emit_event: bool,
}

impl PluginKeybindingRequest {
    pub fn new(id: impl Into<String>, shortcut: impl Into<String>) -> Self {
        Self {
            plugin_id: None,
            id: id.into(),
            title: None,
            shortcut: shortcut.into(),
            snippet: None,
            python_snippet: None,
            console_exec: None,
            ide_command: None,
            emit_event: true,
        }
    }

    pub fn with_plugin_id(mut self, plugin_id: impl Into<String>) -> Self {
        self.plugin_id = Some(plugin_id.into());
        self
    }

    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn with_snippet(mut self, snippet: impl Into<String>) -> Self {
        self.snippet = Some(snippet.into());
        self
    }

    pub fn with_python_snippet(mut self, python_snippet: impl Into<String>) -> Self {
        self.python_snippet = Some(python_snippet.into());
        self
    }

    pub fn with_console_exec(mut self, code: impl Into<String>) -> Self {
        self.console_exec = Some(code.into());
        self
    }

    pub fn with_ide_command(mut self, cmd: impl Into<String>) -> Self {
        self.ide_command = Some(cmd.into());
        self
    }

    pub fn with_emit_event(mut self, emit: bool) -> Self {
        self.emit_event = emit;
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeybindingRegisterResponse {
    pub status: String,
    #[serde(default)]
    pub plugin_id: Option<String>,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub shortcut: Option<String>,
    #[serde(default)]
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginKeybindingSpecInfo {
    pub id: String,
    pub title: String,
    pub shortcut: String,
    #[serde(default)]
    pub snippet: Option<String>,
    #[serde(default)]
    pub python_snippet: Option<String>,
    #[serde(default)]
    pub console_exec: Option<String>,
    #[serde(default)]
    pub ide_command: Option<String>,
    #[serde(default)]
    pub emit_event: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegisteredPluginKeybindingInfo {
    pub plugin_id: String,
    pub spec: PluginKeybindingSpecInfo,
    pub is_dynamic: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeybindingEvent {
    pub plugin_id: String,
    pub id: String,
    pub shortcut: String,
    pub timestamp_ms: u64,
}

/// IPC client to connect any Rust application or plugin to Pole / NeoMir IDE
pub struct PoleClient {
    socket_path: PathBuf,
}

impl PoleClient {
    /// Creates a client by auto-detecting the active Pole socket from NEOMIR_SOCKET / standard paths
    pub fn new() -> Result<Self, PolePluginError> {
        let path = Self::discover_socket()?;
        Ok(Self { socket_path: path })
    }

    /// Creates a client connecting to an explicit socket path
    pub fn with_path<P: AsRef<Path>>(path: P) -> Self {
        Self {
            socket_path: path.as_ref().to_path_buf(),
        }
    }

    pub fn socket_path(&self) -> &Path {
        &self.socket_path
    }

    pub fn is_connected(&self) -> bool {
        self.socket_path.exists()
    }

    /// Discover active socket
    pub fn discover_socket() -> Result<PathBuf, PolePluginError> {
        if let Ok(env_path) = std::env::var("NEOMIR_SOCKET") {
            let p = PathBuf::from(&env_path);
            if p.exists() {
                return Ok(p);
            }
        }
        if let Ok(env_path) = std::env::var("POLE_SOCKET") {
            let p = PathBuf::from(&env_path);
            if p.exists() {
                return Ok(p);
            }
        }

        #[cfg(unix)]
        {
            let runtime_dir = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".to_string());
            let candidates = [
                PathBuf::from(&runtime_dir).join("neomir.sock"),
                PathBuf::from(&runtime_dir).join("pole.sock"),
                PathBuf::from("/tmp/neomir.sock"),
                PathBuf::from("/tmp/pole.sock"),
            ];

            for c in &candidates {
                if c.exists() {
                    return Ok(c.clone());
                }
            }
            Ok(candidates[0].clone())
        }

        #[cfg(not(unix))]
        {
            let temp_dir = std::env::var("TEMP").or_else(|_| std::env::var("TMP")).unwrap_or_else(|_| "C:\\Temp".to_string());
            let p = PathBuf::from(temp_dir).join("neomir.sock");
            Ok(p)
        }
    }

    /// Low-level command send & receive JSON string
    pub fn send_raw(&self, json_payload: &str) -> Result<String, PolePluginError> {
        #[cfg(unix)]
        {
            if !self.socket_path.exists() {
                return Err(PolePluginError::SocketNotFound(self.socket_path.clone()));
            }

            let mut stream = UnixStream::connect(&self.socket_path)?;
            stream.set_read_timeout(Some(Duration::from_millis(3000)))?;
            stream.set_write_timeout(Some(Duration::from_millis(3000)))?;

            let mut payload = json_payload.trim().to_string();
            payload.push('\n');
            stream.write_all(payload.as_bytes())?;
            stream.flush()?;

            let mut reader = BufReader::new(stream);
            let mut response = String::new();
            reader.read_line(&mut response)?;

            let trimmed = response.trim().to_string();
            if trimmed.is_empty() {
                return Err(PolePluginError::Pole("Empty response from Pole server".to_string()));
            }
            Ok(trimmed)
        }

        #[cfg(not(unix))]
        {
            Err(PolePluginError::Pole("Windows socket transport not implemented yet".to_string()))
        }
    }

    /// Send a command struct and deserialize response
    pub fn send_cmd<T: serde::de::DeserializeOwned>(&self, cmd_value: serde_json::Value) -> Result<T, PolePluginError> {
        let raw = serde_json::to_string(&cmd_value)?;
        let resp_str = self.send_raw(&raw)?;
        let val: T = serde_json::from_str(&resp_str)?;
        Ok(val)
    }

    // -------------------------------------------------------------
    // Robot Performer API
    // -------------------------------------------------------------

    pub fn robot_up(&self) -> Result<RobotState, PolePluginError> {
        self.send_cmd(serde_json::json!({ "cmd": "up" }))
    }

    pub fn robot_down(&self) -> Result<RobotState, PolePluginError> {
        self.send_cmd(serde_json::json!({ "cmd": "down" }))
    }

    pub fn robot_left(&self) -> Result<RobotState, PolePluginError> {
        self.send_cmd(serde_json::json!({ "cmd": "left" }))
    }

    pub fn robot_right(&self) -> Result<RobotState, PolePluginError> {
        self.send_cmd(serde_json::json!({ "cmd": "right" }))
    }

    pub fn robot_paint(&self) -> Result<RobotState, PolePluginError> {
        self.send_cmd(serde_json::json!({ "cmd": "paint" }))
    }

    pub fn robot_reset(&self) -> Result<RobotState, PolePluginError> {
        self.send_cmd(serde_json::json!({ "cmd": "reset" }))
    }

    pub fn robot_step_back(&self) -> Result<RobotState, PolePluginError> {
        self.send_cmd(serde_json::json!({ "cmd": "step_back" }))
    }

    pub fn robot_get_state(&self) -> Result<RobotState, PolePluginError> {
        self.send_cmd(serde_json::json!({ "cmd": "get_state" }))
    }

    // -------------------------------------------------------------
    // Turtle Performer API
    // -------------------------------------------------------------

    pub fn turtle_forward(&self, dist: f64) -> Result<TurtleState, PolePluginError> {
        self.send_cmd(serde_json::json!({ "cmd": "turtle_forward", "dist": dist }))
    }

    pub fn turtle_backward(&self, dist: f64) -> Result<TurtleState, PolePluginError> {
        self.send_cmd(serde_json::json!({ "cmd": "turtle_backward", "dist": dist }))
    }

    pub fn turtle_turn_left(&self, angle: f64) -> Result<TurtleState, PolePluginError> {
        self.send_cmd(serde_json::json!({ "cmd": "turtle_left", "angle": angle }))
    }

    pub fn turtle_turn_right(&self, angle: f64) -> Result<TurtleState, PolePluginError> {
        self.send_cmd(serde_json::json!({ "cmd": "turtle_right", "angle": angle }))
    }

    pub fn turtle_pen_down(&self) -> Result<GenericResponse, PolePluginError> {
        self.send_cmd(serde_json::json!({ "cmd": "turtle_pen_down" }))
    }

    pub fn turtle_pen_up(&self) -> Result<GenericResponse, PolePluginError> {
        self.send_cmd(serde_json::json!({ "cmd": "turtle_pen_up" }))
    }

    pub fn turtle_clear(&self) -> Result<GenericResponse, PolePluginError> {
        self.send_cmd(serde_json::json!({ "cmd": "turtle_clear" }))
    }

    pub fn turtle_reset(&self) -> Result<GenericResponse, PolePluginError> {
        self.send_cmd(serde_json::json!({ "cmd": "turtle_reset" }))
    }

    // -------------------------------------------------------------
    // Console Interaction API
    // -------------------------------------------------------------

    pub fn console_print(&self, text: &str) -> Result<GenericResponse, PolePluginError> {
        self.send_cmd(serde_json::json!({ "cmd": "console_print", "text": text }))
    }

    pub fn console_clear(&self) -> Result<GenericResponse, PolePluginError> {
        self.send_cmd(serde_json::json!({ "cmd": "console_clear" }))
    }

    pub fn console_exec(&self, code: &str) -> Result<GenericResponse, PolePluginError> {
        self.send_cmd(serde_json::json!({ "cmd": "exec_console", "text": code }))
    }

    // -------------------------------------------------------------
    // Plugin Keybindings API
    // -------------------------------------------------------------

    fn resolve_plugin_id(explicit: Option<&str>) -> String {
        if let Some(id) = explicit {
            let trimmed = id.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
        if let Ok(env_id) = std::env::var("POLE_PLUGIN_ID") {
            let trimmed = env_id.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
        "plugin".to_string()
    }

    pub fn register_keybinding(
        &self,
        req: &PluginKeybindingRequest,
    ) -> Result<KeybindingRegisterResponse, PolePluginError> {
        let pid = Self::resolve_plugin_id(req.plugin_id.as_deref());
        let mut payload = serde_json::json!({
            "cmd": "register_keybinding",
            "plugin_id": pid,
            "id": req.id,
            "shortcut": req.shortcut,
            "emit_event": req.emit_event,
        });
        if let Some(map) = payload.as_object_mut() {
            if let Some(ref title) = req.title {
                map.insert("title".to_string(), serde_json::Value::String(title.clone()));
            }
            if let Some(ref snippet) = req.snippet {
                map.insert("snippet".to_string(), serde_json::Value::String(snippet.clone()));
            }
            if let Some(ref py_snip) = req.python_snippet {
                map.insert("python_snippet".to_string(), serde_json::Value::String(py_snip.clone()));
            }
            if let Some(ref con_exec) = req.console_exec {
                map.insert("console_exec".to_string(), serde_json::Value::String(con_exec.clone()));
            }
            if let Some(ref ide_cmd) = req.ide_command {
                map.insert("ide_command".to_string(), serde_json::Value::String(ide_cmd.clone()));
            }
        }
        let resp: KeybindingRegisterResponse = self.send_cmd(payload)?;
        if resp.status == "error" {
            return Err(PolePluginError::Pole(
                resp.message
                    .unwrap_or_else(|| "Failed to register keybinding".to_string()),
            ));
        }
        Ok(resp)
    }

    pub fn create_snippet_keybinding(
        &self,
        id: &str,
        title: &str,
        shortcut: &str,
        snippet: &str,
    ) -> Result<KeybindingRegisterResponse, PolePluginError> {
        let req = PluginKeybindingRequest::new(id, shortcut)
            .with_title(title)
            .with_snippet(snippet);
        self.register_keybinding(&req)
    }

    pub fn unregister_keybinding(
        &self,
        id: &str,
        plugin_id: Option<&str>,
    ) -> Result<bool, PolePluginError> {
        let pid = Self::resolve_plugin_id(plugin_id);
        let val: serde_json::Value = self.send_cmd(serde_json::json!({
            "cmd": "unregister_keybinding",
            "plugin_id": pid,
            "id": id,
        }))?;
        Ok(val.get("removed").and_then(|v| v.as_bool()).unwrap_or(false))
    }

    pub fn clear_keybindings(&self, plugin_id: Option<&str>) -> Result<usize, PolePluginError> {
        let pid = Self::resolve_plugin_id(plugin_id);
        let val: serde_json::Value = self.send_cmd(serde_json::json!({
            "cmd": "clear_plugin_keybindings",
            "plugin_id": pid,
        }))?;
        Ok(val
            .get("removed_count")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as usize)
    }

    pub fn list_keybindings(
        &self,
        plugin_id: Option<&str>,
    ) -> Result<Vec<RegisteredPluginKeybindingInfo>, PolePluginError> {
        let mut payload = serde_json::json!({ "cmd": "list_keybindings" });
        if let Some(pid) = plugin_id {
            if let Some(map) = payload.as_object_mut() {
                map.insert(
                    "plugin_id".to_string(),
                    serde_json::Value::String(pid.trim().to_string()),
                );
            }
        }
        #[derive(Deserialize)]
        struct ListResp {
            #[serde(default)]
            keybindings: Vec<RegisteredPluginKeybindingInfo>,
        }
        let resp: ListResp = self.send_cmd(payload)?;
        Ok(resp.keybindings)
    }

    pub fn poll_keybinding_events(
        &self,
        plugin_id: Option<&str>,
    ) -> Result<Vec<KeybindingEvent>, PolePluginError> {
        let pid = Self::resolve_plugin_id(plugin_id);
        #[derive(Deserialize)]
        struct EventsResp {
            #[serde(default)]
            events: Vec<KeybindingEvent>,
        }
        let resp: EventsResp = self.send_cmd(serde_json::json!({
            "cmd": "poll_keybinding_events",
            "plugin_id": pid,
        }))?;
        Ok(resp.events)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_keybinding_request_builder() {
        let req = PluginKeybindingRequest::new("insert_square", "Ctrl+Shift+Q")
            .with_plugin_id("turtle")
            .with_title("Square Template")
            .with_snippet("нц 4 раз\n  вперед 50\nкц\n")
            .with_python_snippet("for _ in range(4):\n    forward(50)\n")
            .with_emit_event(false);
        assert_eq!(req.id, "insert_square");
        assert_eq!(req.shortcut, "Ctrl+Shift+Q");
        assert_eq!(req.plugin_id.as_deref(), Some("turtle"));
        assert_eq!(req.title.as_deref(), Some("Square Template"));
        assert!(!req.emit_event);
        let json = serde_json::to_value(&req).unwrap();
        assert_eq!(json["id"], "insert_square");
        assert_eq!(json["shortcut"], "Ctrl+Shift+Q");
    }
}
