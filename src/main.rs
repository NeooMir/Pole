mod lang;
mod plugins;
mod robot;
mod ui;

use crate::ui::AppWindow;
use adw::prelude::*;

const APP_ID: &str = "io.github.NeooMir.Pole";

fn main() -> glib::ExitCode {
    let app = adw::Application::builder()
        .application_id(APP_ID)
        .build();

    app.connect_activate(build_ui);
    app.run()
}

fn build_ui(app: &adw::Application) {
    let app_window = AppWindow::new(app);
    app_window.window.present();
}

#[cfg(test)]
mod tests {
    use crate::lang::compile_source;
    use crate::lang::vm::{StepResult, VirtualMachine};
    use crate::plugins::PluginMetadata;
    use crate::robot::RobotField;
    use crate::ui::editor_view::format_snippet_with_indent;
    use crate::ui::keybindings::{InsertCommand, KeybindingsConfig, Shortcut};
    use crate::ui::settings_dialog::AppSettings;
    use gtk::gdk;

    fn run_kumir_with_field(
        code: &str,
        mut field: RobotField,
    ) -> Result<(String, RobotField, VirtualMachine), String> {
        let mut vm = compile_source(code)?;
        let mut out = String::new();
        let mut steps = 0usize;
        loop {
            match vm.step(&mut field) {
                StepResult::Output(s) => out.push_str(&s),
                StepResult::Finished => return Ok((out, field, vm)),
                StepResult::Error { line, message } => {
                    return Err(format!("line {}: {}", line, message));
                }
                StepResult::NeedInput { vars, line } => {
                    return Err(format!("unexpected input at line {}: {:?}", line, vars));
                }
                StepResult::Stepped { .. } | StepResult::RobotMoved { .. } => {}
            }
            steps += 1;
            if steps > 50_000 {
                return Err("step limit exceeded in test".to_string());
            }
        }
    }

    fn run_kumir(code: &str) -> Result<String, String> {
        let (out, _, _) = run_kumir_with_field(code, RobotField::new(10, 10))?;
        Ok(out)
    }

    #[test]
    fn test_robot_goal_verification() {
        let mut field = RobotField::new(5, 5);
        field.paint_cell(); // Закрасили (0,0)
        field.move_robot(&crate::robot::Direction::Right).unwrap();
        field.paint_cell(); // Закрасили (1,0)

        // Цель: робот в (1,0) и закрашены (0,0) и (1,0)
        let mut goal_painted = vec![vec![false; 5]; 5];
        goal_painted[0][0] = true;
        goal_painted[0][1] = true;

        let goal = crate::robot::GoalField {
            painted: goal_painted,
            robot_x: Some(1),
            robot_y: Some(0),
        };

        assert!(field.verify_goal(&goal), "Robot should match goal state");

        // Отрицательный тест
        let bad_goal = crate::robot::GoalField {
            painted: vec![vec![false; 5]; 5],
            robot_x: Some(0),
            robot_y: Some(0),
        };
        assert!(!field.verify_goal(&bad_goal), "Robot should not match bad goal state");
    }

    #[test]
    fn test_robot_loop_execution() {
        let code = r#"использовать Робот
алг
нач
    нц 3 раз
        вправо
        закрасить
    кц
кон
"#;
        let mut vm = compile_source(code).expect("Compilation must succeed");
        let mut field = RobotField::new(10, 10);
        assert_eq!(field.robot_x, 0);

        let mut steps = 0;
        loop {
            let res = vm.step(&mut field);
            match res {
                StepResult::Finished => break,
                StepResult::Error { message, .. } => panic!("VM error: {}", message),
                _ => {}
            }
            steps += 1;
            assert!(steps < 50, "Infinite loop detected");
        }

        assert_eq!(field.robot_x, 3);
        assert!(field.painted[0][1]);
        assert!(field.painted[0][2]);
        assert!(field.painted[0][3]);
    }

    #[test]
    fn test_multiple_runs_reexecution() {
        let code = r#"использовать Робот
алг
нач
    вправо
    закрасить
кон
"#;
        let mut field = RobotField::new(10, 10);

        // Run 1
        let mut vm1 = compile_source(code).expect("Compilation must succeed");
        loop {
            match vm1.step(&mut field) {
                StepResult::Finished => break,
                _ => {}
            }
        }
        assert_eq!(field.robot_x, 1);
        assert!(field.painted[0][1]);

        // Re-execute: reset field execution and compile fresh VM
        field.reset_execution();
        assert_eq!(field.robot_x, 0);
        assert!(!field.painted[0][1]);

        // Run 2 must succeed identically
        let mut vm2 = compile_source(code).expect("Compilation must succeed");
        loop {
            match vm2.step(&mut field) {
                StepResult::Finished => break,
                _ => {}
            }
        }
        assert_eq!(field.robot_x, 1);
        assert!(field.painted[0][1]);
    }

    #[test]
    fn test_turtle_plugin_discovery() {
        use crate::plugins::PluginEngine;
        let mut engine = PluginEngine::global().lock().unwrap();
        engine.rescan_plugins();
        let plugins = engine.list_plugins();
        let found = plugins.iter().any(|p| p.id == "turtle");
        assert!(found, "Turtle plugin must be discovered from plugins directory");
    }

    #[test]
    fn test_plugin_metadata_json() {
        let json = r#"{
            "id": "test.plugin",
            "name": "Test Plugin",
            "version": "1.2.3",
            "author": "Alice",
            "description": "A demo plugin",
            "enabled": true,
            "entry": "main.py"
        }"#;

        let meta = PluginMetadata::from_json(json).expect("Must parse plugin json");
        assert_eq!(meta.id, "test.plugin");
        assert_eq!(meta.name, "Test Plugin");
        assert_eq!(meta.version, "1.2.3");
        assert_eq!(meta.author, "Alice");
        assert!(meta.enabled);
        assert_eq!(meta.entry, Some("main.py".to_string()));

        let serialized = meta.to_json();
        let meta2 = PluginMetadata::from_json(&serialized).expect("Must re-parse serialized json");
        assert_eq!(meta2.id, meta.id);
        assert_eq!(meta2.name, meta.name);
        assert_eq!(meta2.entry, Some("main.py".to_string()));
        assert!(meta2.keybindings.is_empty());
    }

    #[test]
    fn test_plugin_keybinding_registry_and_ipc() {
        use crate::plugins::ipc::IpcServer;
        use crate::plugins::PluginKeybindingRegistry;

        let pid = "__test_kb_plugin__";
        PluginKeybindingRegistry::clear_plugin(pid, false);

        // 1. Parse manifest with declarative keybindings
        let manifest_json = r#"{
            "id": "__test_kb_plugin__",
            "name": "KB Test Plugin",
            "keybindings": [
                {
                    "id": "insert_demo",
                    "title": "Insert Demo",
                    "shortcut": "Ctrl+Shift+D",
                    "snippet": "алг Демо\nнач\n  $CURSOR\nкон\n",
                    "python_snippet": "print('demo')\n"
                }
            ]
        }"#;
        let meta = PluginMetadata::from_json(manifest_json).expect("Must parse manifest with keybindings");
        assert_eq!(meta.keybindings.len(), 1);
        assert_eq!(meta.keybindings[0].id, "insert_demo");
        assert_eq!(meta.keybindings[0].shortcut, "Ctrl+Shift+D");

        // 2. Dynamic registration via IPC handler
        let reg_payload = serde_json::json!({
            "cmd": "register_keybinding",
            "plugin_id": pid,
            "id": "dyn_action",
            "title": "Dynamic Action",
            "shortcut": "Ctrl+Shift+K",
            "ide_command": "up",
            "emit_event": true
        });
        let resp_str = IpcServer::handle_keybinding_command("register_keybinding", Some(&reg_payload))
            .expect("register_keybinding must return JSON response");
        let resp_val: serde_json::Value = serde_json::from_str(&resp_str).unwrap();
        assert_eq!(resp_val["status"], "ok");
        assert_eq!(resp_val["shortcut"], "Ctrl + Shift + K");

        // 3. Listing via IPC handler
        let list_payload = serde_json::json!({ "cmd": "list_keybindings", "plugin_id": pid });
        let list_str = IpcServer::handle_keybinding_command("list_keybindings", Some(&list_payload)).unwrap();
        let list_val: serde_json::Value = serde_json::from_str(&list_str).unwrap();
        assert_eq!(list_val["status"], "ok");
        assert_eq!(list_val["keybindings"].as_array().unwrap().len(), 1);
        assert_eq!(list_val["keybindings"][0]["spec"]["id"], "dyn_action");

        // 4. Event queue push & IPC poll
        PluginKeybindingRegistry::push_event(pid, "dyn_action", "Ctrl + Shift + K");
        let poll_payload = serde_json::json!({ "cmd": "poll_keybinding_events", "plugin_id": pid });
        let poll_str = IpcServer::handle_keybinding_command("poll_keybinding_events", Some(&poll_payload)).unwrap();
        let poll_val: serde_json::Value = serde_json::from_str(&poll_str).unwrap();
        assert_eq!(poll_val["events"].as_array().unwrap().len(), 1);
        assert_eq!(poll_val["events"][0]["id"], "dyn_action");
        // Queue should be drained after poll
        assert!(PluginKeybindingRegistry::poll_events(pid).is_empty());

        // 5. KeybindingsConfig override for plugin shortcuts
        let mut kb_cfg = KeybindingsConfig::default();
        let default_sc = kb_cfg
            .effective_plugin_shortcut(pid, "dyn_action", "Ctrl+Shift+K")
            .expect("Valid default shortcut");
        assert_eq!(default_sc.to_display_string(), "Ctrl + Shift + K");

        let custom_sc = Shortcut::from_config_string("Ctrl+Shift+M").unwrap();
        kb_cfg.set_plugin_override(pid, "dyn_action", custom_sc.clone());
        assert_eq!(
            kb_cfg
                .effective_plugin_shortcut(pid, "dyn_action", "Ctrl+Shift+K")
                .unwrap()
                .to_display_string(),
            "Ctrl + Shift + M"
        );

        // 6. Unregister & cleanup
        let unreg_payload = serde_json::json!({ "cmd": "unregister_keybinding", "plugin_id": pid, "id": "dyn_action" });
        let unreg_str = IpcServer::handle_keybinding_command("unregister_keybinding", Some(&unreg_payload)).unwrap();
        let unreg_val: serde_json::Value = serde_json::from_str(&unreg_str).unwrap();
        assert_eq!(unreg_val["removed"], true);

        PluginKeybindingRegistry::clear_plugin(pid, false);
    }

    #[test]
    fn test_keybindings_parsing_and_format() {
        let sc = Shortcut::new(gdk::Key::F10, false, true, false);
        assert_eq!(sc.to_display_string(), "Shift + F10");
        assert_eq!(sc.to_config_string(), "Shift+F10");

        let parsed = Shortcut::from_config_string("Shift+F10").expect("Must parse Shift+F10");
        assert_eq!(parsed.key, gdk::Key::F10);
        assert!(parsed.shift);
        assert!(!parsed.ctrl);
        assert!(!parsed.alt);

        let parsed_ctrl_s = Shortcut::from_config_string("Ctrl+S").expect("Must parse Ctrl+S");
        assert!(parsed_ctrl_s.ctrl);
        assert_eq!(parsed_ctrl_s.to_display_string(), "Ctrl + S");

        let parsed_ctrl_4 = Shortcut::from_config_string("Ctrl+4").expect("Must parse Ctrl+4");
        assert!(parsed_ctrl_4.ctrl);
        assert!(!parsed_ctrl_4.alt);
        assert_eq!(parsed_ctrl_4.to_display_string(), "Ctrl + 4");

        // Cross-layout matching: Ctrl+S matches Cyrillic 'ы' when Control modifier is pressed
        assert!(parsed_ctrl_s.matches(gdk::Key::Cyrillic_yeru, gdk::ModifierType::CONTROL_MASK));

        let default_cfg = KeybindingsConfig::default();
        assert_eq!(default_cfg.run.to_display_string(), "F5");
        assert_eq!(default_cfg.step.to_display_string(), "F10");
        assert_eq!(default_cfg.reset.to_display_string(), "F8");
        assert_eq!(default_cfg.ins_robot.to_display_string(), "Ctrl + 1");
        assert_eq!(default_cfg.ins_while.to_display_string(), "Ctrl + 4");
        assert_eq!(default_cfg.ins_input.to_display_string(), "Ctrl + 9");
    }

    #[test]
    fn test_command_snippet_formatting_and_no_alt_defaults() {
        let cfg = KeybindingsConfig::default();
        assert!(!cfg.run.alt && !cfg.step.alt && !cfg.reset.alt && !cfg.load.alt && !cfg.save.alt);
        for &cmd in InsertCommand::all() {
            let sc = cfg.get_insert(cmd);
            assert!(!sc.alt, "Default binding for {:?} must not use Alt", cmd);
            assert!(sc.ctrl, "Default binding for {:?} should use Ctrl", cmd);
        }

        let (robot_text, robot_cursor) =
            format_snippet_with_indent(InsertCommand::UseRobot.snippet(false), "");
        assert_eq!(robot_text, "использовать Робот\n");
        assert_eq!(robot_cursor, "использовать Робот\n".chars().count());

        let (while_text, while_cursor) =
            format_snippet_with_indent(InsertCommand::WhileLoop.snippet(false), "  ");
        assert_eq!(while_text, "нц пока \n    \n  кц\n");
        assert_eq!(while_cursor, "нц пока ".chars().count());

        let (py_while, _) = format_snippet_with_indent(InsertCommand::WhileLoop.snippet(true), "    ");
        assert_eq!(py_while, "while :\n        \n");
    }

    #[test]
    fn test_app_settings_persistence() {
        let default_settings = AppSettings::default();
        assert_eq!(default_settings.language, "ru");
        assert!(!default_settings.vim_mode);

        let json = serde_json::to_string(&default_settings).expect("Serialization must succeed");
        let loaded: AppSettings = serde_json::from_str(&json).expect("Deserialization must succeed");
        assert_eq!(loaded.language, "ru");
        assert_eq!(loaded.theme, default_settings.theme);
        assert!(!loaded.vim_mode);

        let mut custom = default_settings.clone();
        custom.language = "en".to_string();
        custom.vim_mode = true;
        let json_custom = serde_json::to_string(&custom).unwrap();
        let loaded_custom: AppSettings = serde_json::from_str(&json_custom).unwrap();
        assert_eq!(loaded_custom.language, "en");
        assert!(loaded_custom.vim_mode);
    }

    #[test]
    fn test_english_kumir_program_execution() {
        let code = "alg test_en\nbegin\n  right\n  down\n  paint\nend\n";
        let mut vm = compile_source(code).expect("Should compile English KuMir");
        let mut field = RobotField::new(10, 10);
        loop {
            match vm.step(&mut field) {
                StepResult::Finished => break,
                StepResult::Error { message, .. } => panic!("Execution error: {}", message),
                _ => {}
            }
        }
        assert_eq!(field.robot_x, 1);
        assert_eq!(field.robot_y, 1);
        assert!(field.painted[1][1]);
    }

    #[test]
    fn test_i18n_dictionary() {
        use crate::ui::i18n::Language;
        let en = Language::En;
        let ru = Language::Ru;
        assert_eq!(en.tr("run"), "Run");
        assert_eq!(ru.tr("run"), "Выполнить");
        assert_eq!(en.tr("settings_title"), "Pole Settings");
        assert_eq!(ru.tr("settings_title"), "Настройки Поле");
        assert_eq!(en.tr("theme_title"), "Color Theme");
        assert_eq!(ru.tr("theme_title"), "Тема оформления");
        assert!(en.is_en());
        assert!(!ru.is_en());
        assert_eq!(Language::from_code("en"), Language::En);
        assert_eq!(Language::from_code("ru"), Language::Ru);
    }

    #[test]
    fn test_robot_step_back() {
        let mut field = RobotField::new(10, 10);
        assert_eq!(field.robot_x, 0);
        assert_eq!(field.robot_y, 0);

        let _ = field.move_robot(&crate::robot::Direction::Right);
        assert_eq!(field.robot_x, 1);
        assert_eq!(field.robot_y, 0);

        let _ = field.move_robot(&crate::robot::Direction::Down);
        assert_eq!(field.robot_x, 1);
        assert_eq!(field.robot_y, 1);

        let stepped = field.step_back();
        assert!(stepped);
        assert_eq!(field.robot_x, 1);
        assert_eq!(field.robot_y, 0);

        let stepped2 = field.step_back();
        assert!(stepped2);
        assert_eq!(field.robot_x, 0);
        assert_eq!(field.robot_y, 0);

        let stepped3 = field.step_back();
        assert!(!stepped3);
        assert_eq!(field.robot_x, 0);
        assert_eq!(field.robot_y, 0);
    }

    #[test]
    fn test_syntax_mode_toggle() {
        use crate::ui::editor_view::SyntaxMode;
        assert_eq!(SyntaxMode::from_str("kumir"), SyntaxMode::Kumir);
        assert_eq!(SyntaxMode::from_str("python"), SyntaxMode::Python);
        assert_eq!(SyntaxMode::from_str("py"), SyntaxMode::Python);
        assert_eq!(SyntaxMode::from_str("jupyter"), SyntaxMode::Jupyter);
        assert_eq!(SyntaxMode::from_str("ipynb"), SyntaxMode::Jupyter);
        assert_eq!(SyntaxMode::from_str("unknown"), SyntaxMode::Kumir);
        assert_eq!(SyntaxMode::Kumir.as_str(), "kumir");
        assert_eq!(SyntaxMode::Python.as_str(), "python");
        assert_eq!(SyntaxMode::Jupyter.as_str(), "jupyter");
    }

    #[test]
    fn test_scratch_blocks_to_kumir_and_execution() {
        use crate::ui::blocks_view::{generate_kumir, Block, BlockKind, ConditionKind};
        let blocks = vec![
            Block { id: 1, kind: BlockKind::MoveRight },
            Block { id: 2, kind: BlockKind::Paint },
            Block {
                id: 3,
                kind: BlockKind::RepeatTimes {
                    times: 2,
                    body: vec![
                        Block { id: 4, kind: BlockKind::MoveDown },
                        Block { id: 5, kind: BlockKind::Paint },
                    ],
                },
            },
            Block {
                id: 6,
                kind: BlockKind::RepeatWhile {
                    cond: ConditionKind::RightFree,
                    body: vec![
                        Block { id: 7, kind: BlockKind::MoveRight },
                    ],
                },
            },
            Block {
                id: 8,
                kind: BlockKind::If {
                    cond: ConditionKind::CellClean,
                    then_body: vec![
                        Block { id: 9, kind: BlockKind::Paint },
                    ],
                },
            },
        ];

        let code = generate_kumir(&blocks);
        assert!(code.contains("использовать Робот"));
        assert!(code.contains("алг"));
        assert!(code.contains("нач"));
        assert!(code.contains("вправо"));
        assert!(code.contains("закрасить"));
        assert!(code.contains("нц 2 раз"));
        assert!(code.contains("нц пока справа свободно"));
        assert!(code.contains("если клетка чистая то"));
        assert!(code.contains("кц"));
        assert!(code.contains("все"));
        assert!(code.contains("кон"));

        let mut vm = compile_source(&code).expect("Generated KuMir code must compile");
        let mut field = RobotField::new(10, 10);
        let mut steps = 0;
        loop {
            match vm.step(&mut field) {
                StepResult::Finished => break,
                StepResult::Error { message, .. } => panic!("VM step failed: {}", message),
                _ => {}
            }
            steps += 1;
            assert!(steps < 200, "Too many steps");
        }

        assert_eq!(field.robot_y, 2);
        assert_eq!(field.robot_x, 9);
        assert!(field.painted[2][9]);
    }

    #[test]
    fn test_scratch_kumir_to_blocks_roundtrip() {
        use crate::ui::blocks_view::{generate_kumir, parse_kumir_to_blocks, BlockKind};
        let src = r#"использовать Робот
алг
нач
    вправо
    закрасить
    нц 3 раз
        вниз
        закрасить
    кц
    нц пока справа свободно
        вправо
    кц
кон
"#;
        let mut nid = 0;
        let blocks = parse_kumir_to_blocks(src, &mut nid).expect("Should parse into blocks");
        assert_eq!(blocks.len(), 4);
        assert_eq!(blocks[0].kind, BlockKind::MoveRight);
        assert_eq!(blocks[1].kind, BlockKind::Paint);
        match &blocks[2].kind {
            BlockKind::RepeatTimes { times, body } => {
                assert_eq!(*times, 3);
                assert_eq!(body.len(), 2);
            }
            _ => panic!("Expected RepeatTimes block"),
        }
        match &blocks[3].kind {
            BlockKind::RepeatWhile { cond, body } => {
                assert_eq!(*cond, crate::ui::blocks_view::ConditionKind::RightFree);
                assert_eq!(body.len(), 1);
            }
            _ => panic!("Expected RepeatWhile block"),
        }

        let gen_code = generate_kumir(&blocks);
        let vm = compile_source(&gen_code).expect("Roundtripped code must compile");
        assert!(!vm.instructions.is_empty());
    }

    #[test]
    fn test_scratch_presets_compilation_and_execution() {
        use crate::ui::blocks_view::{generate_kumir, Block, BlockKind, ConditionKind};

        let presets = vec![
            vec![
                Block { id: 1, kind: BlockKind::MoveRight },
                Block { id: 2, kind: BlockKind::Paint },
                Block { id: 3, kind: BlockKind::MoveRight },
                Block { id: 4, kind: BlockKind::Paint },
                Block { id: 5, kind: BlockKind::MoveDown },
                Block { id: 6, kind: BlockKind::Paint },
            ],
            vec![
                Block {
                    id: 1,
                    kind: BlockKind::RepeatTimes {
                        times: 3,
                        body: vec![Block { id: 2, kind: BlockKind::MoveRight }, Block { id: 3, kind: BlockKind::Paint }],
                    },
                },
                Block {
                    id: 4,
                    kind: BlockKind::RepeatTimes {
                        times: 3,
                        body: vec![Block { id: 5, kind: BlockKind::MoveDown }, Block { id: 6, kind: BlockKind::Paint }],
                    },
                },
            ],
            vec![Block {
                id: 1,
                kind: BlockKind::RepeatTimes {
                    times: 4,
                    body: vec![
                        Block { id: 2, kind: BlockKind::MoveRight },
                        Block { id: 3, kind: BlockKind::Paint },
                        Block { id: 4, kind: BlockKind::MoveDown },
                        Block { id: 5, kind: BlockKind::Paint },
                    ],
                },
            }],
            vec![Block {
                id: 1,
                kind: BlockKind::RepeatWhile {
                    cond: ConditionKind::RightFree,
                    body: vec![Block { id: 2, kind: BlockKind::MoveRight }, Block { id: 3, kind: BlockKind::Paint }],
                },
            }],
        ];

        for blocks in presets {
            let code = generate_kumir(&blocks);
            let mut vm = compile_source(&code).expect("Preset must compile to valid KuMir VM");
            let mut field = RobotField::new(10, 10);
            let mut steps = 0;
            loop {
                match vm.step(&mut field) {
                    StepResult::Finished => break,
                    StepResult::Error { message, .. } => panic!("Execution error: {}", message),
                    _ => {}
                }
                steps += 1;
                assert!(steps < 200, "Overrun");
            }
        }
    }

    #[test]
    fn test_turtle_state_operations_and_step_back() {
        use crate::ui::turtle_view::TurtleState;
        let mut t = TurtleState::new();
        assert_eq!(t.x, 0.0);
        assert_eq!(t.y, 0.0);
        assert_eq!(t.angle, 90.0);
        assert!(t.pen_down);
        assert!(t.lines.is_empty());

        t.forward(100.0);
        assert!((t.x - 0.0).abs() < 1e-4);
        assert!((t.y - 100.0).abs() < 1e-4);
        assert_eq!(t.lines.len(), 1);

        t.turn_right(90.0);
        assert!((t.angle - 0.0).abs() < 1e-4);

        t.forward(50.0);
        assert!((t.x - 50.0).abs() < 1e-4);
        assert!((t.y - 100.0).abs() < 1e-4);
        assert_eq!(t.lines.len(), 2);

        t.set_pen(false);
        t.forward(30.0);
        assert_eq!(t.lines.len(), 2);

        assert!(t.step_back());
        assert!((t.x - 50.0).abs() < 1e-4);

        assert!(t.step_back());
        assert!(t.pen_down);

        assert!(t.step_back());
        assert!((t.x - 0.0).abs() < 1e-4);
        assert_eq!(t.lines.len(), 1);

        t.reset();
        assert_eq!(t.x, 0.0);
        assert_eq!(t.y, 0.0);
        assert_eq!(t.angle, 90.0);
        assert!(t.pen_down);
        assert!(t.lines.is_empty());
        assert!(!t.step_back());
    }

    #[test]
    fn test_docs_window_and_i18n_integrity() {
        use crate::ui::i18n::Language;
        let ru = Language::Ru;
        let en = Language::En;

        assert_eq!(ru.tr("menu_docs"), "Документация");
        assert_eq!(en.tr("menu_docs"), "Documentation");

        let checked_keys = [
            "run", "step", "reset", "menu_docs", "menu_load", "menu_save",
            "syntax_kumir", "syntax_python", "syntax_jupyter", "mode_text", "mode_blocks",
            "scratch_title", "scratch_motion", "scratch_control",
        ];

        for key in &checked_keys {
            let val_ru = ru.tr(key);
            let val_en = en.tr(key);
            assert!(!val_ru.contains("(Scratch)"), "Must not contain (Scratch)");
            assert!(!val_ru.contains("(КуМир)"), "Must not contain (КуМир)");
            assert!(!val_en.contains("(Scratch)"), "Must not contain (Scratch)");
            for ch in val_ru.chars().chain(val_en.chars()) {
                let code = ch as u32;
                let is_emoji = (0x1F300..=0x1F9FF).contains(&code) || (0x2600..=0x26FF).contains(&code);
                assert!(!is_emoji, "Found forbidden emoji in translation key {}: {}", key, ch);
            }
        }
    }

    #[test]
    fn test_kumir_vm_marginalia_realtime_state() {
        let code = r#"использовать Робот
алг
нач
цел х
х := 10 + 5
вправо
вывод "Привет"
кон"#;
        let mut vm = compile_source(code).expect("Should compile code");
        let mut field = RobotField::new(10, 10);

        loop {
            match vm.step(&mut field) {
                StepResult::Finished => break,
                StepResult::Error { message, line } => panic!("Unexpected error at line {}: {}", line, message),
                _ => {}
            }
        }

        let m = vm.marginalia();
        assert!(m.values().any(|v| v.contains("15") && v.contains("х")), "Marginalia should capture x = 15");
        assert!(m.values().any(|v| v == "вправо"), "Marginalia should capture вправо");
        assert!(m.values().any(|v| v.contains("Привет")), "Marginalia should capture print output");
    }

    #[test]
    fn test_python_runtime_isolation_and_command_setup() {
        use crate::lang::python_runtime::PythonRuntime;

        let (interp, _) = PythonRuntime::find_interpreter();
        assert!(!interp.to_string_lossy().is_empty());

        let cmd = PythonRuntime::create_command();
        let envs: Vec<_> = cmd.get_envs().collect();
        assert!(envs.iter().any(|(k, v)| k.to_str() == Some("PYTHONNOUSERSITE") && v.and_then(|val| val.to_str()) == Some("1")),
            "Command must isolate python from user OS packages (PYTHONNOUSERSITE=1)");
        assert!(envs.iter().any(|(k, v)| k.to_str() == Some("PYTHONUNBUFFERED") && v.and_then(|val| val.to_str()) == Some("1")),
            "Command must enable unbuffered stdout");
        assert!(envs.iter().any(|(k, _v)| k.to_str() == Some("PYTHONPATH")),
            "Command must inject isolated PYTHONPATH with pole library");

        let wrapped = PythonRuntime::wrap_user_script("print('Hello from embedded Python')");
        assert!(wrapped.contains("from pole import robot"), "Wrapped script must import pole");
        assert!(wrapped.contains("print('Hello from embedded Python')"));

        let mut check_cmd = PythonRuntime::create_command();
        let output = check_cmd.arg("-c").arg(&wrapped).output().expect("Python check must execute");
        assert!(output.status.success(), "Wrapped python script failed: {}", String::from_utf8_lossy(&output.stderr));

        let repl_wrapped = PythonRuntime::wrap_repl_code("\"1 + 2\"");
        let mut repl_cmd = PythonRuntime::create_command();
        let repl_out = repl_cmd.arg("-c").arg(&repl_wrapped).output().expect("REPL check must execute");
        assert!(repl_out.status.success(), "Wrapped REPL script failed: {}", String::from_utf8_lossy(&repl_out.stderr));

        let user_script = "from pole import robot\nassert robot is not None\n";
        let wrapped_user = PythonRuntime::wrap_user_script(user_script);
        let mut user_cmd = PythonRuntime::create_command();
        let user_out = user_cmd.arg("-c").arg(&wrapped_user).output().expect("Execution must succeed");
        assert!(user_out.status.success(), "Execution of 'from pole import robot' failed: {}", String::from_utf8_lossy(&user_out.stderr));
    }

    #[test]
    fn test_welcome_project_types() {
        use crate::ui::i18n::Language;
        use crate::ui::welcome_view::ProjectType;

        let types = ProjectType::all();
        assert_eq!(types.len(), 4);

        for pt in types {
            assert!(!pt.title(Language::En).is_empty());
            assert!(!pt.title(Language::Ru).is_empty());
            assert!(!pt.subtitle(Language::En).is_empty());
            assert!(!pt.subtitle(Language::Ru).is_empty());
            assert!(!pt.default_project_name(Language::En).is_empty());
            assert!(!pt.default_project_name(Language::Ru).is_empty());
            assert!(!pt.file_extension().is_empty());
            assert!(!pt.starter_code().is_empty());
        }

        assert_eq!(ProjectType::KumirRobot.file_extension(), "kum");
        assert_eq!(ProjectType::PythonRobot.file_extension(), "py");
        assert_eq!(ProjectType::PythonTurtle.file_extension(), "py");
        assert_eq!(ProjectType::JupyterNotebook.file_extension(), "ipynb");
    }

    #[test]
    fn test_jupyter_notebook_extraction() {
        use crate::lang::python_runtime::PythonRuntime;
        use crate::ui::welcome_view::ProjectType;

        let ipynb = ProjectType::JupyterNotebook.starter_code();
        let extracted = PythonRuntime::extract_code_from_ipynb(ipynb);
        assert!(extracted.contains("from pole import robot"));
        assert!(extracted.contains("robot.right()"));
        assert!(extracted.contains("robot.paint()"));
        assert!(!extracted.contains("Interactive environment"));

        let wrapped = PythonRuntime::wrap_user_script(ipynb);
        assert!(wrapped.contains("robot.paint()"));
    }

    // -------------------------------------------------------------------------
    // KuMir language features & compiler/VM bug-fix regression tests
    // -------------------------------------------------------------------------

    #[test]
    fn test_kumir_functions_recursion_and_params() {
        let code = r#"цел глобал := 100
алг Главная
нач
  цел а := 5, б
  Обменять(а, б)
  вывод Факт(5), ";", Фиб(7), ";", а, ";", б, ";", ПолучитьГлобал
кон

алг цел Факт(арг цел n)
нач
  если n <= 1 то
    знач := 1
  иначе
    знач := n * Факт(n - 1)
  все
кон

алг цел Фиб(арг цел n)
нач
  если n <= 2 то знач := 1
  иначе знач := Фиб(n - 1) + Фиб(n - 2)
  все
кон

алг Обменять(арг цел x, рез цел y)
нач
  x := x + 10
  y := x * 2
кон

алг цел ПолучитьГлобал
нач
  знач := глобал + 23
кон
"#;
        let out = run_kumir(code).expect("Functions and recursion must succeed");
        assert_eq!(out, "120;13;5;30;123");
    }

    #[test]
    fn test_kumir_argrez_and_multiword_alg() {
        let code = r#"алг Старт
нач
  цел s := 3
  Удвоить число(s)
  вывод s
кон

алг Удвоить число(аргрез цел к)
нач
  к := к * 2
кон
"#;
        let out = run_kumir(code).expect("argrez and multiword alg name must succeed");
        assert_eq!(out, "6");
    }

    #[test]
    fn test_kumir_contracts_dano_nado_utv() {
        let ok_code = r#"алг Тест
нач
  вывод ПлюсОдин(5)
кон

алг цел ПлюсОдин(арг цел n)
дано n >= 0
надо знач > n
нач
  утв n < 1000
  знач := n + 1
кон
"#;
        assert_eq!(run_kumir(ok_code).unwrap(), "6");

        let bad_dano = r#"алг Тест
нач
  вывод ПлюсОдин(-1)
кон
алг цел ПлюсОдин(арг цел n)
дано n >= 0
нач
  знач := n + 1
кон
"#;
        assert!(run_kumir(bad_dano).is_err(), "Failing precondition дано must error");

        let bad_utv = r#"алг Тест
нач
  утв 2 > 5
кон
"#;
        assert!(run_kumir(bad_utv).is_err(), "Failing assertion утв must error");
    }

    #[test]
    fn test_kumir_choose_repeat_until_break_and_for() {
        let code = r#"алг Контроль
нач
  цел i, res := 0
  нц для i от 1 до 5
    выбор
      при i = 1 : res := res + 1
      при i = 3 : res := res + 10
      иначе res := res + 100
    все
  кц
  | Loop bounds evaluated once: mutating n in body must not extend loop
  цел n := 3, cnt := 0
  нц для i от 1 до n
    n := 10
    cnt := cnt + 1
  кц
  | Postcondition loop
  цел p := 1
  нц
    p := p * 2
  кц при p >= 16
  | Infinite loop + break (выход)
  цел b := 0
  нц
    b := b + 1
    если b = 4 то выход все
  кц
  вывод res, ",", cnt, ",", p, ",", b
кон
"#;
        let out = run_kumir(code).expect("Control flow must succeed");
        assert_eq!(out, "311,3,16,4");
    }

    #[test]
    fn test_kumir_arrays_1d_and_2d_and_bounds() {
        let code = r#"алг Массивы
нач
  цел n := 3
  целтаб а[-1:1], м[1:2, 1:n]
  цел i, j, сумма := 0
  нц для i от -1 до 1
    а[i] := (i + 2) * 10
    сумма := сумма + а[i]
  кц
  м[2, 3] := 77
  м[1, 1] := м[2, 3] + а[0]
  вывод сумма, ",", м[1, 1]
кон
"#;
        let out = run_kumir(code).expect("Arrays must work");
        assert_eq!(out, "60,97");

        let oob = r#"алг ОшибкаМассива
нач
  целтаб а[1:3]
  а[4] := 1
кон
"#;
        assert!(run_kumir(oob).is_err(), "Out-of-bounds array write must fail");
    }

    #[test]
    fn test_kumir_strings_and_builtins() {
        let code = r#"алг СтрокиИМатематика
нач
  лит с := "Привет"
  сим ч := с[1]
  с[2] := 'л'
  вещ р := 2 ** 3 ** 2
  вывод ч, "|", с, "|", с[2:4], "|", длин(с), "|", поз("ли", с), "|", поз("ле", с), "|", р, "|"
  вывод -7 div 3, "|", -7 mod 3, "|", abs(-42), "|", int(3.9), "|", (2 = 2.0)
кон
"#;
        let out = run_kumir(code).expect("Strings and math built-ins must work");
        assert_eq!(out, "П|Пливет|лив|6|2|0|512|-3|2|42|3|да");
    }

    #[test]
    fn test_kumir_print_formatting_and_case_insensitivity() {
        let code = r#"алг Формат
нач
  цел Сумма := 7
  вещ пи := 3.14159
  вывод "|", сумма:4, "|", пи:6:2, "|"
кон
"#;
        let out = run_kumir(code).expect("Formatted print and case-insensitive lookup must work");
        assert_eq!(out, "|   7|  3.14|");
    }

    #[test]
    fn test_kumir_interactive_input_need_input() {
        let code = r#"алг ВводТест
нач
  цел а, б
  ввод а, б
  вывод а + б
кон
"#;
        let mut vm = compile_source(code).expect("Should compile");
        let mut field = RobotField::new(5, 5);
        let mut out = String::new();
        let mut fed = false;

        loop {
            match vm.step(&mut field) {
                StepResult::NeedInput { vars, .. } => {
                    assert_eq!(vars, vec!["а".to_string(), "б".to_string()]);
                    assert!(!fed, "Should prompt once");
                    vm.feed_input("17 25");
                    fed = true;
                }
                StepResult::Output(s) => out.push_str(&s),
                StepResult::Finished => break,
                StepResult::Error { line, message } => panic!("Unexpected error at {}: {}", line, message),
                _ => {}
            }
        }
        assert_eq!(out, "42");
    }

    #[test]
    fn test_kumir_robot_temperature_radiation() {
        let code = r#"исп Робот
алг Датчики
нач
  вправо
  вывод температура:0:1, ",", радиация:0:1
кон
"#;
        let mut field = RobotField::new(5, 5);
        field.temperature[0][1] = 24.5;
        field.radiation[0][1] = 3.2;
        let (out, f, _) = run_kumir_with_field(code, field).expect("Robot sensors must run");
        assert_eq!(f.robot_x, 1);
        assert_eq!(out, "24.5,3.2");
    }

    #[test]
    fn test_kumir_bug_fixes_compile_and_runtime_errors() {
        // 1. Undefined subroutine call must fail compilation (instead of jumping to PC 0)
        assert!(compile_source("алг А\nнач\nНесуществующий()\nкон").is_err());

        // 2. '=' used instead of ':=' in statement must fail compilation cleanly
        assert!(compile_source("алг А\nнач\nцел х\nх = 5\nкон").is_err());

        // 3. Missing 'нач' must fail compilation cleanly
        assert!(compile_source("алг А\nкон").is_err());

        // 4. Unknown lexer character must fail compilation cleanly
        assert!(compile_source("алг А\nнач\nвывод @\nкон").is_err());

        // 5. Step 0 in for-loop must produce runtime error
        assert!(run_kumir("алг А\nнач\nцел i\nнц для i от 1 до 5 шаг 0\nкц\nкон").is_err());

        // 6. Integer overflow must return runtime error instead of panicking
        let ovf = format!("алг А\nнач\nцел х := {}\nвывод х + 1\nкон", i64::MAX);
        assert!(run_kumir(&ovf).is_err());
    }
}
