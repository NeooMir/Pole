use std::path::{Path, PathBuf};
use std::process::Command;

/// Management of embedded and isolated Python runtime environment for Pole.
pub struct PythonRuntime;

impl PythonRuntime {
    /// Discovers the most suitable Python interpreter, prioritizing embedded or bundled
    /// Python distributed with the application to avoid reliance on host OS packages.
    pub fn find_interpreter() -> (PathBuf, bool) {
        // 1. Check explicit POLE_PYTHON environment variable
        if let Ok(custom_path) = std::env::var("POLE_PYTHON") {
            let p = PathBuf::from(custom_path);
            if p.exists() {
                return (p, true);
            }
        }

        // 2. Check layout adjacent to the Pole executable
        if let Ok(exe_path) = std::env::current_exe() {
            if let Some(exe_dir) = exe_path.parent() {
                // Windows embedded layout: <exe_dir>/python/python.exe or <exe_dir>/python.exe
                let win_candidates = [
                    exe_dir.join("python").join("python.exe"),
                    exe_dir.join("python.exe"),
                    exe_dir.join("bin").join("python.exe"),
                ];
                for cand in &win_candidates {
                    if cand.exists() {
                        return (cand.clone(), true);
                    }
                }

                // Linux / Flatpak standalone layout:
                let nix_candidates = [
                    exe_dir.join("python").join("bin").join("python3"),
                    exe_dir.join("python3"),
                    exe_dir.join("..").join("lib").join("pole").join("python").join("bin").join("python3"),
                    exe_dir.join("..").join("share").join("pole").join("python-embed").join("bin").join("python3"),
                ];
                for cand in &nix_candidates {
                    if cand.exists() {
                        return (cand.clone(), true);
                    }
                }
            }
        }

        // 3. Flatpak isolated binary inside sandbox (/app/bin/python3)
        let flatpak_py = PathBuf::from("/app/bin/python3");
        if flatpak_py.exists() {
            return (flatpak_py, true);
        }

        // 4. Local virtual environments in project (for development and unit testing)
        let local_candidates = [
            PathBuf::from("./python_embed/bin/python3"),
            PathBuf::from("./.venv/bin/python3"),
            PathBuf::from("./python/venv/bin/python3"),
            PathBuf::from("./python_embed/python.exe"),
            PathBuf::from("./.venv/Scripts/python.exe"),
        ];
        for cand in &local_candidates {
            if cand.exists() {
                return (cand.clone(), true);
            }
        }

        // 5. System fallback interpreter from host OS
        #[cfg(target_os = "windows")]
        {
            (PathBuf::from("python.exe"), false)
        }
        #[cfg(not(target_os = "windows"))]
        {
            (PathBuf::from("python3"), false)
        }
    }

    /// Ensures that bundled Python packages for Pole (`pole`, `pypole`, `neoomir_pypole`)
    /// are present on the local filesystem and returns their base directory for PYTHONPATH.
    pub fn ensure_bundled_python_dir() -> PathBuf {
        let base_dir = std::env::temp_dir().join("pole_python_bundle");
        let pypole_dir = base_dir.join("pypole");
        let pole_dir = base_dir.join("pole");
        let neoomir_dir = base_dir.join("neoomir_pypole");

        let files = [
            ("__init__.py", include_str!("../../python/pypole/__init__.py")),
            ("client.py", include_str!("../../python/pypole/client.py")),
            ("errors.py", include_str!("../../python/pypole/errors.py")),
            ("robot.py", include_str!("../../python/pypole/robot.py")),
            ("turtle.py", include_str!("../../python/pypole/turtle.py")),
        ];

        for dir in [&pypole_dir, &pole_dir, &neoomir_dir] {
            let _ = std::fs::create_dir_all(dir);
            for (name, content) in &files {
                let file_path = dir.join(name);
                let _ = std::fs::write(file_path, content);
            }
        }

        base_dir
    }

    /// Returns the list of directories for PYTHONPATH, ensuring access to the `pole` module.
    pub fn get_pythonpath_dirs() -> Vec<PathBuf> {
        let mut dirs = Vec::new();

        // 1. Embedded fallback bundle (guarantees presence under all working dirs and distributions)
        dirs.push(Self::ensure_bundled_python_dir());

        // 2. Compile-time repository root
        dirs.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("python"));

        // 3. Traversal up from current executable
        if let Ok(exe_path) = std::env::current_exe() {
            let mut cur = exe_path.clone();
            for _ in 0..5 {
                if let Some(parent) = cur.parent() {
                    let py_cand = parent.join("python");
                    if py_cand.exists() {
                        dirs.push(py_cand);
                    }
                    let share_cand = parent.join("share").join("pole").join("python");
                    if share_cand.exists() {
                        dirs.push(share_cand);
                    }
                    let lib_cand = parent.join("lib").join("pole").join("python");
                    if lib_cand.exists() {
                        dirs.push(lib_cand);
                    }
                    cur = parent.to_path_buf();
                } else {
                    break;
                }
            }
        }

        // 4. Current workspace / repository root
        dirs.push(PathBuf::from("python"));
        dirs.push(PathBuf::from("."));

        // 5. Flatpak and system install dirs
        dirs.push(PathBuf::from("/app/share/pole/python"));
        dirs.push(PathBuf::from("/usr/share/pole/python"));
        dirs.push(PathBuf::from("/usr/local/share/pole/python"));

        dirs
    }

    /// Creates a configured `std::process::Command` instance, fully isolated
    /// from host OS packages (PYTHONNOUSERSITE=1, unbuffered I/O, and correct PYTHONPATH).
    pub fn create_command() -> Command {
        let (interp, is_embedded) = Self::find_interpreter();
        let mut cmd = Command::new(&interp);

        // Isolation: do not load user ~/.local/lib/python*/site-packages from host OS
        cmd.env("PYTHONNOUSERSITE", "1");
        // Do not buffer output to allow real-time console streaming
        cmd.env("PYTHONUNBUFFERED", "1");
        // Do not write .pyc bytecode cache files in user folders
        cmd.env("PYTHONDONTWRITEBYTECODE", "1");

        if is_embedded {
            cmd.env("POLE_EMBEDDED_PYTHON", "1");
        }

        // Construct isolated PYTHONPATH with pole module included
        let separator = if cfg!(target_os = "windows") { ";" } else { ":" };
        let mut path_entries = Vec::new();

        for d in Self::get_pythonpath_dirs() {
            if d.exists() {
                if let Ok(abs) = d.canonicalize() {
                    path_entries.push(abs.to_string_lossy().to_string());
                } else {
                    path_entries.push(d.to_string_lossy().to_string());
                }
            }
        }

        if let Ok(existing_pp) = std::env::var("PYTHONPATH") {
            if !existing_pp.is_empty() {
                path_entries.push(existing_pp);
            }
        }

        let combined_pythonpath = path_entries.join(separator);
        cmd.env("PYTHONPATH", combined_pythonpath);

        cmd
    }

    /// Wraps user script code for execution with preloaded `robot` and `turtle` instances.
    pub fn wrap_user_script(user_code: &str) -> String {
        let code_to_run = if user_code.trim_start().starts_with('{') && user_code.contains("\"cells\"") {
            Self::extract_code_from_ipynb(user_code)
        } else {
            user_code.to_string()
        };

        format!(
            r#"import sys, os

# Prepend bundled pole module path to sys.path
for p in os.environ.get("PYTHONPATH", "").split(os.pathsep):
    if p and p not in sys.path:
        sys.path.insert(0, p)

for mod_name in ("pypole", "pole", "neoomir_pypole"):
    try:
        m = __import__(mod_name)
        sys.modules.setdefault("pole", m)
        sys.modules.setdefault("pypole", m)
        sys.modules.setdefault("neoomir_pypole", m)
    except ImportError:
        pass

try:
    try:
        from pypole import robot, turtle, робот, черепаха
    except ImportError:
        from pole import robot, turtle, робот, черепаха
    # Top-level Robot command aliases
    up = robot.up
    down = robot.down
    left = robot.left
    right = robot.right
    paint = robot.paint
    reset = robot.reset
    step_back = robot.step_back
    вверх = robot.вверх
    вниз = robot.вниз
    влево = robot.влево
    вправо = robot.вправо
    закрасить = robot.закрасить
    сброс = robot.сброс
    шаг_назад = robot.шаг_назад

    # Top-level Turtle command aliases
    forward = turtle.forward
    backward = turtle.backward
    turn_left = turtle.left
    turn_right = turtle.right
    pen_down = turtle.pen_down
    pen_up = turtle.pen_up
    clear = turtle.clear
    home = turtle.home
    вперёд = вперед = turtle.вперёд
    назад = turtle.назад
    налево = turtle.влево
    направо = turtle.вправо
    опустить_хвост = turtle.опустить_хвост
    поднять_хвост = turtle.поднять_хвост
    очистить_холст = turtle.очистить
    домой = turtle.домой
except Exception as _e:
    pass

# User script code:
{}
"#,
            code_to_run
        )
    }

    /// Extracts runnable Python code from Jupyter Notebook (*.ipynb) JSON structure
    pub fn extract_code_from_ipynb(ipynb_json: &str) -> String {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(ipynb_json) {
            if let Some(cells) = val.get("cells").and_then(|c| c.as_array()) {
                let mut combined = String::new();
                for cell in cells {
                    let cell_type = cell.get("cell_type").and_then(|t| t.as_str()).unwrap_or("");
                    if cell_type == "code" {
                        if let Some(source) = cell.get("source") {
                            if let Some(lines) = source.as_array() {
                                for line in lines {
                                    if let Some(s) = line.as_str() {
                                        combined.push_str(s);
                                    }
                                }
                                combined.push('\n');
                            } else if let Some(s) = source.as_str() {
                                combined.push_str(s);
                                combined.push('\n');
                            }
                        }
                    }
                }
                if !combined.trim().is_empty() {
                    return combined;
                }
            }
        }
        ipynb_json.to_string()
    }

    /// Wraps REPL input line for interactive Python console.
    pub fn wrap_repl_code(code_literal_json: &str) -> String {
        format!(
            r#"import sys, os, json

for p in os.environ.get("PYTHONPATH", "").split(os.pathsep):
    if p and p not in sys.path:
        sys.path.insert(0, p)

for mod_name in ("pypole", "pole", "neoomir_pypole"):
    try:
        m = __import__(mod_name)
        sys.modules.setdefault("pole", m)
        sys.modules.setdefault("pypole", m)
        sys.modules.setdefault("neoomir_pypole", m)
    except ImportError:
        pass

try:
    try:
        from pypole import robot, turtle, робот, черепаха
    except ImportError:
        from pole import robot, turtle, робот, черепаха
    up = robot.up
    down = robot.down
    left = robot.left
    right = robot.right
    paint = robot.paint
    reset = robot.reset
    вверх = robot.вверх
    вниз = robot.вниз
    влево = robot.влево
    вправо = robot.вправо
    закрасить = robot.закрасить
    сброс = robot.сброс
    forward = turtle.forward
    backward = turtle.backward
    turn_left = turtle.left
    turn_right = turtle.right
    pen_down = turtle.pen_down
    pen_up = turtle.pen_up
    clear = turtle.clear
    home = turtle.home
    вперёд = вперед = turtle.вперёд
    назад = turtle.назад
    налево = turtle.влево
    направо = turtle.вправо
except Exception:
    pass

code_input = {}
try:
    res = eval(compile(code_input, "<console>", "eval"))
    if res is not None:
        print(repr(res))
except SyntaxError:
    exec(compile(code_input, "<console>", "exec"))
"#,
            code_literal_json
        )
    }
}
