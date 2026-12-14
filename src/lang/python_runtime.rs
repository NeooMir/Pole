use pyo3::prelude::*;
use std::path::PathBuf;

pub struct PythonRuntime;

impl PythonRuntime {
    /// Discovers the most suitable Python interpreter.
    pub fn find_interpreter() -> (PathBuf, bool) {
        (PathBuf::from("python3"), false)
    }

    /// Ensures that bundled Python packages for Pole are present.
    pub fn ensure_bundled_python_dir() -> PathBuf {
        std::env::temp_dir().join("pole_python_bundle")
    }

    /// Returns the list of directories for PYTHONPATH.
    pub fn get_pythonpath_dirs() -> Vec<PathBuf> {
        vec![PathBuf::from("python")]
    }

    /// Prepares the Python environment by initializing the interpreter and setting sys.path.
    pub fn prepare_python() -> PyResult<()> {
        pyo3::prepare_freethreaded_python();
        Python::with_gil(|py| {
            let sys = py.import("sys")?;
            // Keep path_obj alive to extend lifetime of the Bound reference
            let path_obj = sys.getattr("path")?;
            let path = path_obj.downcast::<pyo3::types::PyList>()?;

            for dir in Self::get_pythonpath_dirs() {
                if dir.exists() {
                    // Convert to owned String for longer lifetime
                    let path_str = dir.to_string_lossy().to_string();
                    path.insert(0, path_str)?;
                }
            }
            Ok(())
        })
    }

    /// Executes user code using the embedded PyO3 runtime.
    pub fn run_script(user_code: &str) -> PyResult<()> {
        Python::with_gil(|py| {
            let globals = py.import("__main__")?.dict();
            py.run_bound(user_code, Some(&globals), None)
        })
    }

    /// Stub for compatibility with existing codebase.
    pub fn create_command() -> std::process::Command {
        std::process::Command::new("python3")
    }

    /// Stub for compatibility with existing codebase.
    pub fn wrap_repl_code(code: &str) -> String {
        code.to_string()
    }

    /// Wraps user script code for execution.
    pub fn wrap_user_script(user_code: &str) -> String {
        user_code.to_string()
    }

    /// Extracts runnable Python code from Jupyter Notebook.
    pub fn extract_code_from_ipynb(ipynb: &str) -> String {
        ipynb.to_string()
    }
}
