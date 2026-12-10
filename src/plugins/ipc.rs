use crate::plugins::{PluginKeybindingRegistry, PluginKeybindingSpec};
use crate::robot::{Direction, RobotField};
use crate::ui::console_view::ConsoleView;
use crate::ui::field_view::RobotFieldView;
use crate::ui::turtle_view::{TurtleState, TurtleView};
use gtk::glib;
use gtk::prelude::*;
use std::cell::RefCell;
use std::io::{BufRead, BufReader, Write};
#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

pub struct IpcServer;

struct IpcRequest {
    command: String,
    response_tx: Sender<String>,
}

impl IpcServer {
    pub fn socket_path() -> PathBuf {
        #[cfg(unix)]
        {
            let base = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".to_string());
            PathBuf::from(base).join("neomir.sock")
        }
        #[cfg(not(unix))]
        {
            let base = std::env::var("TEMP").unwrap_or_else(|_| "C:\\Temp".to_string());
            PathBuf::from(base).join("neomir.sock")
        }
    }

    #[cfg(not(unix))]
    pub fn start(
        _field: Rc<RefCell<RobotField>>,
        _field_view: Rc<RobotFieldView>,
        _turtle: Rc<RefCell<TurtleState>>,
        _turtle_view: Rc<TurtleView>,
        _console: Rc<ConsoleView>,
        _status_label: gtk::Label,
    ) {
        // Windows IPC server stub
    }

    #[cfg(unix)]
    pub fn start(
        field: Rc<RefCell<RobotField>>,
        field_view: Rc<RobotFieldView>,
        turtle: Rc<RefCell<TurtleState>>,
        turtle_view: Rc<TurtleView>,
        console: Rc<ConsoleView>,
        status_label: gtk::Label,
    ) {
        let sock_path = Self::socket_path();
        if sock_path.exists() {
            let _ = std::fs::remove_file(&sock_path);
        }

        let listener = match UnixListener::bind(&sock_path) {
            Ok(l) => l,
            Err(e) => {
                eprintln!("[IPC] Не удалось запустить Unix socket listener: {}", e);
                return;
            }
        };

        let (ipc_tx, ipc_rx) = mpsc::channel::<IpcRequest>();
        let ipc_rx = Arc::new(Mutex::new(ipc_rx));

        // Poll command queue in the main GUI thread via GLib timer (15 ms ~ 60 fps)
        let rx_for_main = ipc_rx.clone();
        let f = field.clone();
        let fv = field_view.clone();
        let t = turtle.clone();
        let tv = turtle_view.clone();
        let con = console.clone();
        let status = status_label.clone();

        glib::timeout_add_local(Duration::from_millis(15), move || {
            if let Ok(rx) = rx_for_main.try_lock() {
                while let Ok(req) = rx.try_recv() {
                    let resp = Self::handle_command(&req.command, &f, &fv, &t, &tv, &con, &status);
                    let _ = req.response_tx.send(resp);
                }
            }
            glib::ControlFlow::Continue
        });

        // Background thread for listening to incoming socket connections
        thread::spawn(move || {
            for stream in listener.incoming() {
                match stream {
                    Ok(client) => {
                        let tx_clone = ipc_tx.clone();
                        thread::spawn(move || {
                            Self::handle_client(client, tx_clone);
                        });
                    }
                    Err(e) => {
                        eprintln!("[IPC] Ошибка подключения клиента: {}", e);
                        break;
                    }
                }
            }
        });
    }

    #[cfg(unix)]
    fn handle_client(stream: UnixStream, ipc_tx: Sender<IpcRequest>) {
        let mut writer = match stream.try_clone() {
            Ok(s) => s,
            Err(_) => return,
        };
        let reader = BufReader::new(stream);

        for line in reader.lines().flatten() {
            let trimmed = line.trim().to_string();
            if trimmed.is_empty() {
                continue;
            }

            let (tx, rx) = mpsc::channel();
            if ipc_tx
                .send(IpcRequest {
                    command: trimmed,
                    response_tx: tx,
                })
                .is_err()
            {
                break;
            }

            if let Ok(resp) = rx.recv_timeout(Duration::from_millis(2000)) {
                let _ = writeln!(writer, "{}", resp);
                let _ = writer.flush();
            } else {
                let _ = writeln!(writer, r#"{{"status":"error","message":"timeout"}}"#);
                let _ = writer.flush();
            }
        }
    }

    pub(crate) fn handle_command(
        raw_cmd: &str,
        field: &Rc<RefCell<RobotField>>,
        field_view: &Rc<RobotFieldView>,
        turtle: &Rc<RefCell<TurtleState>>,
        turtle_view: &Rc<TurtleView>,
        console: &Rc<ConsoleView>,
        status: &gtk::Label,
    ) -> String {
        let cmd = raw_cmd.trim();
        let parsed_json: Option<serde_json::Value> = if cmd.starts_with('{') {
            serde_json::from_str(cmd).ok()
        } else {
            None
        };

        // Extract command name from JSON or text string
        let cmd_name = if cmd.starts_with('{') {
            extract_cmd_val(parsed_json.as_ref(), "cmd")
                .or_else(|| extract_cmd_val(parsed_json.as_ref(), "command"))
                .unwrap_or_else(|| "unknown".to_string())
        } else {
            cmd.to_string()
        };

        if let Some(kb_resp) = Self::handle_keybinding_command(&cmd_name, parsed_json.as_ref()) {
            return kb_resp;
        }

        match cmd_name.as_str() {
            // Robot movement and actions
            "move_up" | "up" | "вверх" => {
                let mut f = field.borrow_mut();
                match f.move_robot(&Direction::Up) {
                    Ok(_) => {
                        field_view.widget.queue_draw();
                        let msg = format!("Робот: шаг вверх ({}, {})", f.robot_x + 1, f.robot_y + 1);
                        console.log_action(&msg);
                        status.set_text(&msg);
                        format_state(&f, "ok", None)
                    }
                    Err(err) => {
                        field_view.widget.queue_draw();
                        console.log_action(&err);
                        status.set_text(&err);
                        format_state(&f, "crash", Some(&err))
                    }
                }
            }
            "move_down" | "down" | "вниз" => {
                let mut f = field.borrow_mut();
                match f.move_robot(&Direction::Down) {
                    Ok(_) => {
                        field_view.widget.queue_draw();
                        let msg = format!("Робот: шаг вниз ({}, {})", f.robot_x + 1, f.robot_y + 1);
                        console.log_action(&msg);
                        status.set_text(&msg);
                        format_state(&f, "ok", None)
                    }
                    Err(err) => {
                        field_view.widget.queue_draw();
                        console.log_action(&err);
                        status.set_text(&err);
                        format_state(&f, "crash", Some(&err))
                    }
                }
            }
            "move_left" | "left" | "влево_робот" => {
                let mut f = field.borrow_mut();
                match f.move_robot(&Direction::Left) {
                    Ok(_) => {
                        field_view.widget.queue_draw();
                        let msg = format!("Робот: шаг влево ({}, {})", f.robot_x + 1, f.robot_y + 1);
                        console.log_action(&msg);
                        status.set_text(&msg);
                        format_state(&f, "ok", None)
                    }
                    Err(err) => {
                        field_view.widget.queue_draw();
                        console.log_action(&err);
                        status.set_text(&err);
                        format_state(&f, "crash", Some(&err))
                    }
                }
            }
            "move_right" | "right" | "вправо_робот" => {
                let mut f = field.borrow_mut();
                match f.move_robot(&Direction::Right) {
                    Ok(_) => {
                        field_view.widget.queue_draw();
                        let msg = format!("Робот: шаг вправо ({}, {})", f.robot_x + 1, f.robot_y + 1);
                        console.log_action(&msg);
                        status.set_text(&msg);
                        format_state(&f, "ok", None)
                    }
                    Err(err) => {
                        field_view.widget.queue_draw();
                        console.log_action(&err);
                        status.set_text(&err);
                        format_state(&f, "crash", Some(&err))
                    }
                }
            }
            "paint" | "закрасить" => {
                let mut f = field.borrow_mut();
                f.paint_cell();
                field_view.widget.queue_draw();
                let msg = format!("Робот: клетка ({}, {}) закрашена", f.robot_x + 1, f.robot_y + 1);
                console.log_action(&msg);
                status.set_text(&msg);
                format_state(&f, "ok", None)
            }
            "reset" | "сброс" => {
                let mut f = field.borrow_mut();
                f.reset_execution();
                field_view.widget.queue_draw();
                console.log_action("Робот: сброшен в начальное положение");
                status.set_text("Робот сброшен");
                format_state(&f, "ok", None)
            }
            "step_back" | "return_back" | "шаг_назад" | "возврат" => {
                let mut f = field.borrow_mut();
                let ok = f.step_back();
                field_view.widget.queue_draw();
                if ok {
                    let msg = format!("Робот возвращен назад на позицию ({}, {})", f.robot_x + 1, f.robot_y + 1);
                    console.log_action(&msg);
                    status.set_text(&msg);
                    format_state(&f, "ok", None)
                } else {
                    let msg = "Робот уже в начальной точке".to_string();
                    console.log_action(&msg);
                    status.set_text(&msg);
                    format_state(&f, "ok", Some(&msg))
                }
            }
            // State and sensor queries
            "get_state" | "status" => {
                let f = field.borrow();
                format_state(&f, "ok", None)
            }

            // Turtle commands
            "turtle_forward" | "forward" | "вперед" | "вперёд" | "шаг" => {
                let dist = extract_cmd_num(parsed_json.as_ref(), "dist")
                    .or_else(|| extract_cmd_num(parsed_json.as_ref(), "distance"))
                    .unwrap_or(50.0);
                let mut t = turtle.borrow_mut();
                t.forward(dist);
                turtle_view.widget.queue_draw();
                let msg = format!("Черепаха: вперёд ({:.0}), поз: ({:.0}, {:.0})", dist, t.x, t.y);
                console.log_action(&msg);
                status.set_text(&msg);
                serde_json::json!({"status": "ok", "x": t.x, "y": t.y, "angle": t.angle}).to_string()
            }
            "turtle_backward" | "backward" | "назад" => {
                let dist = extract_cmd_num(parsed_json.as_ref(), "dist")
                    .or_else(|| extract_cmd_num(parsed_json.as_ref(), "distance"))
                    .unwrap_or(50.0);
                let mut t = turtle.borrow_mut();
                t.backward(dist);
                turtle_view.widget.queue_draw();
                let msg = format!("Черепаха: назад ({:.0}), поз: ({:.0}, {:.0})", dist, t.x, t.y);
                console.log_action(&msg);
                status.set_text(&msg);
                serde_json::json!({"status": "ok", "x": t.x, "y": t.y, "angle": t.angle}).to_string()
            }
            "turtle_left" | "turn_left" | "влево" | "налево" | "поворот_влево" => {
                let deg = extract_cmd_num(parsed_json.as_ref(), "angle")
                    .or_else(|| extract_cmd_num(parsed_json.as_ref(), "deg"))
                    .unwrap_or(90.0);
                let mut t = turtle.borrow_mut();
                t.turn_left(deg);
                turtle_view.widget.queue_draw();
                let msg = format!("Черепаха: поворот влево ({:.0}°), угол: {:.0}°", deg, t.angle);
                console.log_action(&msg);
                status.set_text(&msg);
                serde_json::json!({"status": "ok", "angle": t.angle}).to_string()
            }
            "turtle_right" | "turn_right" | "вправо" | "направо" | "поворот_вправо" => {
                let deg = extract_cmd_num(parsed_json.as_ref(), "angle")
                    .or_else(|| extract_cmd_num(parsed_json.as_ref(), "deg"))
                    .unwrap_or(90.0);
                let mut t = turtle.borrow_mut();
                t.turn_right(deg);
                turtle_view.widget.queue_draw();
                let msg = format!("Черепаха: поворот вправо ({:.0}°), угол: {:.0}°", deg, t.angle);
                console.log_action(&msg);
                status.set_text(&msg);
                serde_json::json!({"status": "ok", "angle": t.angle}).to_string()
            }
            "turtle_pen_down" | "pen_down" | "опустить_хвост" | "опусти_хвост" | "перо_вниз" => {
                let mut t = turtle.borrow_mut();
                t.set_pen(true);
                turtle_view.widget.queue_draw();
                let msg = "Черепаха: хвост опущен (рисует)";
                console.log_action(msg);
                status.set_text(msg);
                r#"{"status":"ok","pen":true}"#.to_string()
            }
            "turtle_pen_up" | "pen_up" | "поднять_хвост" | "подними_хвост" | "перо_вверх" => {
                let mut t = turtle.borrow_mut();
                t.set_pen(false);
                turtle_view.widget.queue_draw();
                let msg = "Черепаха: хвост поднят (движется без следа)";
                console.log_action(msg);
                status.set_text(msg);
                r#"{"status":"ok","pen":false}"#.to_string()
            }
            "turtle_clear" | "clear" | "очистить_холст" | "очистить" => {
                let mut t = turtle.borrow_mut();
                t.clear();
                turtle_view.widget.queue_draw();
                let msg = "Черепаха: холст очищен";
                console.log_action(msg);
                status.set_text(msg);
                r#"{"status":"ok"}"#.to_string()
            }
            "turtle_reset" | "домой" | "home" | "сброс_черепахи" => {
                let mut t = turtle.borrow_mut();
                t.reset();
                turtle_view.widget.queue_draw();
                let msg = "Черепаха: возвращена в центр (0, 0)";
                console.log_action(msg);
                status.set_text(msg);
                r#"{"status":"ok"}"#.to_string()
            }
            "turtle_step_back" | "turtle_back" | "step_back_turtle" => {
                let mut t = turtle.borrow_mut();
                let ok = t.step_back();
                turtle_view.widget.queue_draw();
                if ok {
                    let msg = format!("Черепаха: шаг назад, поз: ({:.0}, {:.0})", t.x, t.y);
                    console.log_action(&msg);
                    status.set_text(&msg);
                    serde_json::json!({"status": "ok", "x": t.x, "y": t.y, "angle": t.angle}).to_string()
                } else {
                    let msg = "Черепаха уже в начальной точке".to_string();
                    console.log_action(&msg);
                    status.set_text(&msg);
                    r#"{"status":"ok","message":"already_at_start"}"#.to_string()
                }
            }
            "turtle_status" => {
                let t = turtle.borrow();
                serde_json::json!({
                    "status": "ok",
                    "x": t.x,
                    "y": t.y,
                    "angle": t.angle,
                    "pen": t.pen_down
                })
                .to_string()
            }

            // Console interaction
            "set_console_input" | "console_set_input" => {
                let text = extract_cmd_val(parsed_json.as_ref(), "text").unwrap_or_default();
                console.py_entry.set_text(&text);
                console.switch_to_python();
                serde_json::json!({"status": "ok", "input": text}).to_string()
            }
            "get_console_input" | "console_get_input" => {
                let text = console.py_entry.text().to_string();
                serde_json::json!({"status": "ok", "input": text}).to_string()
            }
            "exec_console" | "console_exec" | "run_console" => {
                if let Some(text) = extract_cmd_val(parsed_json.as_ref(), "text") {
                    console.py_entry.set_text(&text);
                }
                console.switch_to_python();
                console.py_entry.emit_activate();
                r#"{"status":"ok"}"#.to_string()
            }
            "console_print" | "print" => {
                let text = extract_cmd_val(parsed_json.as_ref(), "text").unwrap_or_default();
                console.print_output(&text);
                r#"{"status":"ok"}"#.to_string()
            }
            "console_clear" | "clear_console" => {
                console.clear();
                r#"{"status":"ok"}"#.to_string()
            }

            other => serde_json::json!({
                "status": "error",
                "message": format!("Неизвестная команда: {}", other)
            })
            .to_string(),
        }
    }

    /// Handles plugin keybinding management IPC commands (stateless w.r.t. GTK widgets).
    pub fn handle_keybinding_command(
        cmd_name: &str,
        parsed_json: Option<&serde_json::Value>,
    ) -> Option<String> {
        match cmd_name {
            "register_keybinding" | "create_keybinding" | "add_keybinding" => {
                let plugin_id = extract_cmd_val(parsed_json, "plugin_id")
                    .unwrap_or_else(|| "plugin".to_string());
                let id = extract_cmd_val(parsed_json, "id")
                    .or_else(|| extract_cmd_val(parsed_json, "action"))
                    .or_else(|| extract_cmd_val(parsed_json, "title"))
                    .unwrap_or_default();
                let title = extract_cmd_val(parsed_json, "title").unwrap_or_else(|| id.clone());
                let shortcut = extract_cmd_val(parsed_json, "shortcut").unwrap_or_default();
                let snippet = extract_cmd_val(parsed_json, "snippet");
                let python_snippet = extract_cmd_val(parsed_json, "python_snippet");
                let console_exec = extract_cmd_val(parsed_json, "console_exec");
                let ide_command = extract_cmd_val(parsed_json, "ide_command");
                let emit_event = parsed_json
                    .and_then(|v| v.get("emit_event"))
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true);

                let spec = PluginKeybindingSpec {
                    id: id.clone(),
                    title,
                    shortcut,
                    snippet,
                    python_snippet,
                    console_exec,
                    ide_command,
                    emit_event,
                };

                match PluginKeybindingRegistry::register(&plugin_id, spec, true) {
                    Ok(sc) => Some(
                        serde_json::json!({
                            "status": "ok",
                            "plugin_id": plugin_id,
                            "id": id,
                            "shortcut": sc.to_display_string(),
                        })
                        .to_string(),
                    ),
                    Err(err) => Some(
                        serde_json::json!({
                            "status": "error",
                            "message": err,
                        })
                        .to_string(),
                    ),
                }
            }
            "unregister_keybinding" | "remove_keybinding" | "delete_keybinding" => {
                let plugin_id = extract_cmd_val(parsed_json, "plugin_id")
                    .unwrap_or_else(|| "plugin".to_string());
                let id = extract_cmd_val(parsed_json, "id").unwrap_or_default();
                let removed = PluginKeybindingRegistry::unregister(&plugin_id, &id);
                Some(
                    serde_json::json!({
                        "status": "ok",
                        "plugin_id": plugin_id,
                        "id": id,
                        "removed": removed,
                    })
                    .to_string(),
                )
            }
            "clear_plugin_keybindings" | "clear_keybindings" => {
                let plugin_id = extract_cmd_val(parsed_json, "plugin_id")
                    .unwrap_or_else(|| "plugin".to_string());
                let removed = PluginKeybindingRegistry::clear_plugin(&plugin_id, true);
                Some(
                    serde_json::json!({
                        "status": "ok",
                        "plugin_id": plugin_id,
                        "removed_count": removed,
                    })
                    .to_string(),
                )
            }
            "list_keybindings" => {
                let list = match extract_cmd_val(parsed_json, "plugin_id") {
                    Some(pid) => PluginKeybindingRegistry::list_for_plugin(&pid),
                    None => PluginKeybindingRegistry::list_all(),
                };
                Some(
                    serde_json::json!({
                        "status": "ok",
                        "keybindings": list,
                    })
                    .to_string(),
                )
            }
            "poll_keybinding_events" | "get_keybinding_events" => {
                let plugin_id = extract_cmd_val(parsed_json, "plugin_id")
                    .unwrap_or_else(|| "plugin".to_string());
                let events = PluginKeybindingRegistry::poll_events(&plugin_id);
                Some(
                    serde_json::json!({
                        "status": "ok",
                        "plugin_id": plugin_id,
                        "events": events,
                    })
                    .to_string(),
                )
            }
            _ => None,
        }
    }
}

fn extract_cmd_val(json: Option<&serde_json::Value>, field: &str) -> Option<String> {
    json?.get(field)?.as_str().map(|s| s.to_string())
}

fn extract_cmd_num(json: Option<&serde_json::Value>, field: &str) -> Option<f64> {
    let val = json?.get(field)?;
    val.as_f64()
        .or_else(|| val.as_str().and_then(|s| s.trim().parse::<f64>().ok()))
}

fn format_state(f: &RobotField, status: &str, err_msg: Option<&str>) -> String {
    let mut obj = serde_json::json!({
        "status": status,
        "x": f.robot_x + 1,
        "y": f.robot_y + 1,
        "is_painted": f.is_painted(),
        "crashed": f.crashed,
        "wall_up": f.has_wall(&Direction::Up),
        "wall_down": f.has_wall(&Direction::Down),
        "wall_left": f.has_wall(&Direction::Left),
        "wall_right": f.has_wall(&Direction::Right),
        "temperature": f.get_temperature(),
        "radiation": f.get_radiation()
    });
    if let Some(m) = err_msg {
        if let Some(map) = obj.as_object_mut() {
            map.insert("message".to_string(), serde_json::Value::String(m.to_string()));
        }
    }
    obj.to_string()
}
