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
}
