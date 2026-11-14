use crate::lang::{compile_source, vm::StepResult, vm::VirtualMachine};
use crate::plugins::ipc::IpcServer;
use crate::plugins::PluginEngine;
use crate::robot::RobotField;
use crate::ui::console_view::ConsoleView;
use crate::ui::editor_view::{EditorView, SyntaxMode};
use crate::ui::field_view::RobotFieldView;
use crate::ui::i18n::Language;
use crate::ui::keybindings::KeybindingsConfig;
use crate::ui::settings_dialog::{AppSettings, SettingsDialog};
use crate::ui::theme::ThemeId;
use crate::ui::blocks_view::BlocksView;
use crate::ui::docs_window::DocsWindow;
use crate::ui::welcome_view::{ProjectType, WelcomeView};
use adw::prelude::*;
use gtk::{gdk, glib};
use std::cell::RefCell;
use std::rc::Rc;
use std::thread;
use std::time::Duration;

pub struct AppWindow {
    pub window: adw::ApplicationWindow,
}

impl AppWindow {
    fn set_btn_content(btn: &gtk::Button, icon: &str, label: &str) {
        let content = adw::ButtonContent::new();
        content.set_icon_name(icon);
        content.set_label(label);
        btn.set_child(Some(&content));
    }

    pub fn new(app: &adw::Application) -> Self {
        let window = adw::ApplicationWindow::builder()
            .application(app)
            .title("Pole")
            .default_width(1150)
            .default_height(780)
            .build();

        let app_settings = Rc::new(RefCell::new(AppSettings::load()));
        let current_lang = Language::from_code(&app_settings.borrow().language);
        let lang_ref = Rc::new(RefCell::new(current_lang));

        let field = Rc::new(RefCell::new(RobotField::new(10, 10)));
        let editor_view = Rc::new(EditorView::new());
        let blocks_view = Rc::new(BlocksView::new(current_lang));
        let field_view = Rc::new(RobotFieldView::new(field.clone()));
        let console_view = Rc::new(ConsoleView::new(current_lang));

        let welcome_view = Rc::new(WelcomeView::new(current_lang));
        let main_stack = gtk::Stack::new();
        main_stack.set_transition_type(gtk::StackTransitionType::Crossfade);
        main_stack.set_transition_duration(150);
        main_stack.add_named(&welcome_view.container, Some("welcome"));

        // Sync blocks changes to editor buffer
        {
            let ev = editor_view.clone();
            blocks_view.set_on_change(move |code| {
                ev.buffer.set_text(code);
                ev.update_gutter();
                ev.rehighlight();
            });
        }
        editor_view.buffer.set_text(&blocks_view.to_kumir());
        editor_view.update_gutter();
        editor_view.rehighlight();

        let vm: Rc<RefCell<Option<VirtualMachine>>> = Rc::new(RefCell::new(None));
        let is_running = Rc::new(RefCell::new(false));
        let keybindings = Rc::new(RefCell::new(KeybindingsConfig::load()));



        // Apply saved theme
        let saved_theme = app_settings.borrow().theme.clone();
        if let Some(t) = ThemeId::all().iter().find(|t| t.name() == saved_theme) {
            editor_view.apply_theme(*t);
        }

        // Apply saved Vim mode
        editor_view.vim.set_enabled(app_settings.borrow().vim_mode);

        // Apply saved syntax mode
        let initial_syntax = SyntaxMode::from_str(&app_settings.borrow().syntax_mode);
        editor_view.set_syntax_mode(initial_syntax);

        // Status Label & IPC Server
        let status_label = gtk::Label::new(Some(current_lang.tr("status_ready")));
        status_label.add_css_class("dim-label");

        // Check if the turtle plugin is installed and enabled
        let turtle_plugin_available = {
            let engine = PluginEngine::global().lock().unwrap();
            let plugins = engine.list_plugins();
            plugins.iter().any(|p| p.id == "turtle" && p.enabled)
        };

        // Create TurtleState and TurtleView (always, but only shown when turtle plugin is active)
        let turtle_state = Rc::new(RefCell::new(crate::ui::turtle_view::TurtleState::new()));
        let turtle_view = Rc::new(crate::ui::turtle_view::TurtleView::new(turtle_state.clone()));

        IpcServer::start(
            field.clone(),
            field_view.clone(),
            turtle_state.clone(),
            turtle_view.clone(),
            console_view.clone(),
            status_label.clone(),
        );

        // Top HeaderBar Buttons: Primary Execution Only
        let btn_home = gtk::Button::from_icon_name("go-home-symbolic");
        btn_home.set_tooltip_text(Some(current_lang.tr("tip_home")));
        btn_home.add_css_class("flat");

        let btn_run = gtk::Button::new();
        Self::set_btn_content(&btn_run, "media-playback-start-symbolic", current_lang.tr("run"));
        btn_run.add_css_class("suggested-action");

        let btn_step = gtk::Button::new();
        Self::set_btn_content(&btn_step, "media-seek-forward-symbolic", current_lang.tr("step"));

        blocks_view.set_exec_buttons(btn_run.clone(), btn_step.clone());

        // Mode switch buttons for Text (KuMir) vs Blocks (Scratch)
        let btn_mode_text = gtk::ToggleButton::with_label(current_lang.tr("mode_text"));
        btn_mode_text.add_css_class("flat");
        btn_mode_text.set_active(true);

        let btn_mode_blocks = gtk::ToggleButton::with_label(current_lang.tr("mode_blocks"));
        btn_mode_blocks.add_css_class("flat");
        btn_mode_blocks.set_group(Some(&btn_mode_text));

        // Field Tools Bar
        let field_tools_box = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        field_tools_box.set_margin_start(8);
        field_tools_box.set_margin_end(8);
        field_tools_box.set_margin_top(6);
        field_tools_box.set_margin_bottom(6);

        let lbl_field = gtk::Label::new(Some(current_lang.tr("field_label")));
        lbl_field.add_css_class("heading");
        field_tools_box.append(&lbl_field);

        let btn_clear_walls = gtk::Button::with_label(current_lang.tr("walls"));
        btn_clear_walls.add_css_class("flat");
        btn_clear_walls.set_tooltip_text(Some(current_lang.tr("tip_clear_walls")));
        field_tools_box.append(&btn_clear_walls);

        let btn_clear_paint = gtk::Button::with_label(current_lang.tr("clear_paint"));
        btn_clear_paint.add_css_class("flat");
        btn_clear_paint.set_tooltip_text(Some(current_lang.tr("tip_clear_paint")));
        field_tools_box.append(&btn_clear_paint);

        field_tools_box.append(&gtk::Separator::new(gtk::Orientation::Vertical));

        let btn_size_10 = gtk::Button::with_label("10×10");
        btn_size_10.add_css_class("flat");
        field_tools_box.append(&btn_size_10);

        let btn_size_15 = gtk::Button::with_label("15×15");
        btn_size_15.add_css_class("flat");
        field_tools_box.append(&btn_size_15);

        let btn_size_20 = gtk::Button::with_label("20×20");
        btn_size_20.add_css_class("flat");
        field_tools_box.append(&btn_size_20);

        // Performer Switcher (only visible if turtle plugin is installed)
        // We use a Box that is shown/hidden based on plugin availability
        let performer_sep = gtk::Separator::new(gtk::Orientation::Vertical);
        let btn_performer_robot = gtk::ToggleButton::with_label("Робот");
        btn_performer_robot.add_css_class("flat");
        btn_performer_robot.set_active(true);
        btn_performer_robot.set_tooltip_text(Some("Исполнитель: Робот"));

        let btn_performer_turtle = gtk::ToggleButton::with_label("Черепаха");
        btn_performer_turtle.add_css_class("flat");
        btn_performer_turtle.set_tooltip_text(Some("Исполнитель: Черепаха"));

        // Mutually exclusive: clicking one unsets the other
        btn_performer_turtle.set_group(Some(&btn_performer_robot));

        // Container holding the performer selector - conditionally visible
        let performer_box = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        performer_box.append(&performer_sep);
        performer_box.append(&btn_performer_robot);
        performer_box.append(&btn_performer_turtle);
        performer_box.set_visible(turtle_plugin_available);

        field_tools_box.append(&performer_box);

        // Hamburger Menu Popover (All operations consolidated here)
        let menu_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
        menu_box.set_margin_top(6);
        menu_box.set_margin_bottom(6);
        menu_box.set_margin_start(6);
        menu_box.set_margin_end(6);

        // Section 1: File Operations
        let btn_menu_home = gtk::Button::new();
        Self::set_btn_content(&btn_menu_home, "document-new-symbolic", current_lang.tr("menu_new_project"));
        btn_menu_home.add_css_class("flat");
        menu_box.append(&btn_menu_home);

        let btn_menu_load = gtk::Button::new();
        Self::set_btn_content(&btn_menu_load, "document-open-symbolic", current_lang.tr("menu_load"));
        btn_menu_load.add_css_class("flat");
        menu_box.append(&btn_menu_load);

        let btn_menu_save = gtk::Button::new();
        Self::set_btn_content(&btn_menu_save, "document-save-symbolic", current_lang.tr("menu_save"));
        btn_menu_save.add_css_class("flat");
        menu_box.append(&btn_menu_save);

        menu_box.append(&gtk::Separator::new(gtk::Orientation::Horizontal));

        // Section 2: Execution & Field Control
        let btn_menu_reset = gtk::Button::new();
        Self::set_btn_content(&btn_menu_reset, "view-refresh-symbolic", current_lang.tr("menu_reset"));
        btn_menu_reset.add_css_class("flat");
        menu_box.append(&btn_menu_reset);

        let btn_menu_step_back = gtk::Button::new();
        Self::set_btn_content(&btn_menu_step_back, "edit-undo-symbolic", current_lang.tr("menu_step_back"));
        btn_menu_step_back.add_css_class("flat");
        btn_menu_step_back.set_tooltip_text(Some(current_lang.tr("tip_step_back")));
        menu_box.append(&btn_menu_step_back);

        menu_box.append(&gtk::Separator::new(gtk::Orientation::Horizontal));

        // Section 3: Syntax Mode & Python Environment
        let btn_menu_syntax = gtk::Button::new();
        let initial_syn_label = match initial_syntax {
            SyntaxMode::Kumir => current_lang.tr("syntax_kumir"),
            SyntaxMode::Python => current_lang.tr("syntax_python"),
            SyntaxMode::Jupyter => current_lang.tr("syntax_jupyter"),
        };
        Self::set_btn_content(&btn_menu_syntax, "format-text-code-symbolic", initial_syn_label);
        btn_menu_syntax.add_css_class("flat");
        btn_menu_syntax.set_tooltip_text(Some(current_lang.tr("tip_syntax_toggle")));
        menu_box.append(&btn_menu_syntax);

        let btn_menu_python = gtk::Button::new();
        Self::set_btn_content(&btn_menu_python, "utilities-terminal-symbolic", current_lang.tr("py_console"));
        btn_menu_python.add_css_class("flat");
        menu_box.append(&btn_menu_python);

        menu_box.append(&gtk::Separator::new(gtk::Orientation::Horizontal));

        // Section 4: Application & Help
        let btn_menu_settings = gtk::Button::new();
        Self::set_btn_content(&btn_menu_settings, "preferences-system-symbolic", current_lang.tr("settings"));
        btn_menu_settings.add_css_class("flat");
        menu_box.append(&btn_menu_settings);

        let btn_menu_extensions = gtk::Button::new();
        Self::set_btn_content(&btn_menu_extensions, "application-x-addon-symbolic", current_lang.tr("extensions"));
        btn_menu_extensions.add_css_class("flat");
        menu_box.append(&btn_menu_extensions);

        let btn_menu_docs = gtk::Button::new();
        Self::set_btn_content(&btn_menu_docs, "help-browser-symbolic", current_lang.tr("menu_docs"));
        btn_menu_docs.add_css_class("flat");
        menu_box.append(&btn_menu_docs);

        let btn_menu_about = gtk::Button::new();
        Self::set_btn_content(&btn_menu_about, "help-about-symbolic", current_lang.tr("about"));
        btn_menu_about.add_css_class("flat");
        menu_box.append(&btn_menu_about);

        let menu_popover = gtk::Popover::new();
        menu_popover.set_child(Some(&menu_box));

        let btn_menu = gtk::MenuButton::new();
        btn_menu.set_icon_name("open-menu-symbolic");
        btn_menu.set_tooltip_text(Some(current_lang.tr("main_menu")));
        btn_menu.set_popover(Some(&menu_popover));

        // Title widget
        let initial_subtitle = {
            let f = field.borrow();
            let template = current_lang.tr("title_robot");
            template
                .replacen("{}", &f.width.to_string(), 1)
                .replacen("{}", &f.height.to_string(), 1)
        };
        let title_widget = adw::WindowTitle::new("Pole", &initial_subtitle);

        // Tooltips with shortcut keys
        let update_tooltips = {
            let kb = keybindings.clone();
            let lr = lang_ref.clone();
            let b_run = btn_run.clone();
            let b_step = btn_step.clone();
            let b_m_reset = btn_menu_reset.clone();
            let b_m_load = btn_menu_load.clone();
            let b_m_save = btn_menu_save.clone();
            let b_m_back = btn_menu_step_back.clone();
            let b_m_syn = btn_menu_syntax.clone();
            Rc::new(move || {
                let cfg = kb.borrow();
                let lang = *lr.borrow();
                let tip_run = lang.tr("tip_run").replace("{}", &cfg.run.to_display_string());
                let tip_step = lang.tr("tip_step").replace("{}", &cfg.step.to_display_string());
                let tip_reset = lang.tr("tip_reset").replace("{}", &cfg.reset.to_display_string());
                let tip_open = lang.tr("tip_open").replace("{}", &cfg.load.to_display_string());
                let tip_save = lang.tr("tip_save").replace("{}", &cfg.save.to_display_string());

                b_run.set_tooltip_text(Some(&tip_run));
                b_step.set_tooltip_text(Some(&tip_step));
                b_m_reset.set_tooltip_text(Some(&tip_reset));
                b_m_load.set_tooltip_text(Some(&tip_open));
                b_m_save.set_tooltip_text(Some(&tip_save));
                b_m_back.set_tooltip_text(Some(lang.tr("tip_step_back")));
                b_m_syn.set_tooltip_text(Some(lang.tr("tip_syntax_toggle")));
            })
        };
        update_tooltips();

        // Central Performer synchronization closure (updates title & status, NO EMOJIS)
        let sync_performer_ui = {
            let f = field.clone();
            let fv = field_view.clone();
            let tw = title_widget.clone();
            let lr = lang_ref.clone();
            Rc::new(move || {
                let f_borrow = f.borrow();
                let lang = *lr.borrow();
                let template = lang.tr("title_robot");
                let sub = template
                    .replacen("{}", &f_borrow.width.to_string(), 1)
                    .replacen("{}", &f_borrow.height.to_string(), 1);
                tw.set_subtitle(&sub);
                fv.widget.queue_draw();
            })
        };
        sync_performer_ui();

        // Dynamic language switch updater closure
        let update_ui_language = {
            let lr = lang_ref.clone();
            let b_run = btn_run.clone();
            let b_step = btn_step.clone();
            let b_m_load = btn_menu_load.clone();
            let b_m_save = btn_menu_save.clone();
            let b_m_reset = btn_menu_reset.clone();
            let b_m_back = btn_menu_step_back.clone();
            let b_m_syntax = btn_menu_syntax.clone();
            let b_menu = btn_menu.clone();
            let b_m_settings = btn_menu_settings.clone();
            let b_m_ext = btn_menu_extensions.clone();
            let b_m_docs = btn_menu_docs.clone();
            let b_m_py = btn_menu_python.clone();
            let b_m_about = btn_menu_about.clone();
            let l_field = lbl_field.clone();
            let b_walls = btn_clear_walls.clone();
            let b_paint = btn_clear_paint.clone();
            let con = console_view.clone();
            let is_r = is_running.clone();
            let ut = update_tooltips.clone();
            let sync = sync_performer_ui.clone();
            let ev = editor_view.clone();
            let b_m_text = btn_mode_text.clone();
            let b_m_blocks = btn_mode_blocks.clone();
            let bv_lang = blocks_view.clone();
            let b_home = btn_home.clone();
            let b_m_home = btn_menu_home.clone();
            let wv_lang = welcome_view.clone();

            Rc::new(move || {
                let lang = *lr.borrow();
                let run_label = if *is_r.borrow() { lang.tr("pause") } else { lang.tr("run") };
                let run_icon = if *is_r.borrow() { "media-playback-pause-symbolic" } else { "media-playback-start-symbolic" };
                Self::set_btn_content(&b_run, run_icon, run_label);
                Self::set_btn_content(&b_step, "media-seek-forward-symbolic", lang.tr("step"));

                Self::set_btn_content(&b_m_load, "document-open-symbolic", lang.tr("menu_load"));
                Self::set_btn_content(&b_m_save, "document-save-symbolic", lang.tr("menu_save"));
                Self::set_btn_content(&b_m_reset, "view-refresh-symbolic", lang.tr("menu_reset"));
                Self::set_btn_content(&b_m_back, "edit-undo-symbolic", lang.tr("menu_step_back"));

                let syn_label = match ev.syntax_mode() {
                    SyntaxMode::Kumir => lang.tr("syntax_kumir"),
                    SyntaxMode::Python => lang.tr("syntax_python"),
                    SyntaxMode::Jupyter => lang.tr("syntax_jupyter"),
                };
                Self::set_btn_content(&b_m_syntax, "format-text-code-symbolic", syn_label);

                b_menu.set_tooltip_text(Some(lang.tr("main_menu")));
                Self::set_btn_content(&b_m_settings, "preferences-system-symbolic", lang.tr("settings"));
                Self::set_btn_content(&b_m_ext, "application-x-addon-symbolic", lang.tr("extensions"));
                Self::set_btn_content(&b_m_docs, "help-browser-symbolic", lang.tr("menu_docs"));
                Self::set_btn_content(&b_m_py, "utilities-terminal-symbolic", lang.tr("py_console"));
                Self::set_btn_content(&b_m_about, "help-about-symbolic", lang.tr("about"));

                l_field.set_text(lang.tr("field_label"));
                b_walls.set_label(lang.tr("walls"));
                b_walls.set_tooltip_text(Some(lang.tr("tip_clear_walls")));
                b_paint.set_label(lang.tr("clear_paint"));
                b_paint.set_tooltip_text(Some(lang.tr("tip_clear_paint")));

                con.set_language(lang);
                b_m_text.set_label(lang.tr("mode_text"));
                b_m_blocks.set_label(lang.tr("mode_blocks"));
                bv_lang.set_language(lang);
                b_home.set_tooltip_text(Some(lang.tr("tip_home")));
                Self::set_btn_content(&b_m_home, "document-new-symbolic", lang.tr("menu_new_project"));
                wv_lang.update_language(lang);
                ut();
                sync();
            })
        };

        // Reset function closure
        let do_reset_fn = {
            let vm_clone = vm.clone();
            let f_clone = field.clone();
            let ev_clone = editor_view.clone();
            let fv_clone = field_view.clone();
            let con_clone = console_view.clone();
            let stat_clone = status_label.clone();
            let is_r = is_running.clone();
            let b_run = btn_run.clone();
            let lr_clone = lang_ref.clone();
            let turtle_state_clone = turtle_state.clone();
            let turtle_view_clone = turtle_view.clone();
            Rc::new(move || {
                let lang = *lr_clone.borrow();
                *is_r.borrow_mut() = false;
                Self::set_btn_content(&b_run, "media-playback-start-symbolic", lang.tr("run"));
                *vm_clone.borrow_mut() = None;
                f_clone.borrow_mut().reset_execution();
                fv_clone.widget.queue_draw();
                turtle_state_clone.borrow_mut().reset();
                turtle_view_clone.widget.queue_draw();
                ev_clone.highlight_line(None);
                ev_clone.clear_marginalia();
                stat_clone.set_text(lang.tr("status_ready"));
                con_clone.print_info(lang.tr("field_reset_msg"));
            })
        };

        // Return Robot / Step Back function closure
        let do_step_back_fn = {
            let f_clone = field.clone();
            let fv_clone = field_view.clone();
            let con_clone = console_view.clone();
            let stat_clone = status_label.clone();
            let lr_clone = lang_ref.clone();
            let sync_clone = sync_performer_ui.clone();
            let turtle_state_clone = turtle_state.clone();
            let turtle_view_clone = turtle_view.clone();
            let b_turtle = btn_performer_turtle.clone();
            Rc::new(move || {
                let lang = *lr_clone.borrow();
                if b_turtle.is_active() {
                    let ok = turtle_state_clone.borrow_mut().step_back();
                    turtle_view_clone.widget.queue_draw();
                    if ok {
                        let msg = if lang.is_en() { "Turtle returned back one step" } else { "Черепаха: шаг назад" };
                        con_clone.log_action(msg);
                        stat_clone.set_text(msg);
                    } else {
                        let msg = if lang.is_en() { "Turtle is already at start position" } else { "Черепаха уже в исходной точке" };
                        con_clone.log_action(msg);
                        stat_clone.set_text(msg);
                    }
                    return;
                }

                let mut f = f_clone.borrow_mut();
                let ok = f.step_back();
                let (rx, ry) = (f.robot_x + 1, f.robot_y + 1);
                let (sx, sy) = (f.start_x + 1, f.start_y + 1);
                drop(f);
                fv_clone.widget.queue_draw();
                sync_clone();

                if ok {
                    let template = lang.tr("status_robot_backed");
                    let msg = template.replacen("{}", &rx.to_string(), 1).replacen("{}", &ry.to_string(), 1);
                    con_clone.log_action(&msg);
                    stat_clone.set_text(&msg);
                } else {
                    let template = lang.tr("status_already_at_start");
                    let msg = template.replacen("{}", &sx.to_string(), 1).replacen("{}", &sy.to_string(), 1);
                    con_clone.log_action(&msg);
                    stat_clone.set_text(&msg);
                }
            })
        };

        // File Open / Load closure
        let do_load_fn = {
            let win = window.clone();
            let ev = editor_view.clone();
            let con = console_view.clone();
            let lr = lang_ref.clone();
            let st = app_settings.clone();
            let b_m_syn = btn_menu_syntax.clone();
            let bv_clone = blocks_view.clone();
            let wv_load = welcome_view.clone();
            let m_stack_load = main_stack.clone();
            let tw_load = title_widget.clone();
            Rc::new(move || {
                let lang = *lr.borrow();
                let dialog = gtk::FileChooserNative::new(
                    Some(lang.tr("dialog_open_title")),
                    Some(&win),
                    gtk::FileChooserAction::Open,
                    Some(lang.tr("btn_open")),
                    Some(lang.tr("cancel")),
                );
                let filter_kum = gtk::FileFilter::new();
                filter_kum.set_name(Some(lang.tr("filter_kumir")));
                filter_kum.add_pattern("*.kum");
                dialog.add_filter(&filter_kum);

                let filter_py = gtk::FileFilter::new();
                filter_py.set_name(Some("Python (*.py)"));
                filter_py.add_pattern("*.py");
                dialog.add_filter(&filter_py);

                let filter_ipynb = gtk::FileFilter::new();
                filter_ipynb.set_name(Some("Jupyter Notebook (*.ipynb)"));
                filter_ipynb.add_pattern("*.ipynb");
                dialog.add_filter(&filter_ipynb);

                let filter_all = gtk::FileFilter::new();
                filter_all.set_name(Some(lang.tr("filter_all")));
                filter_all.add_pattern("*");
                dialog.add_filter(&filter_all);

                let ev_clone = ev.clone();
                let con_clone = con.clone();
                let lr_clone = lr.clone();
                let st_clone = st.clone();
                let b_syn_clone = b_m_syn.clone();
                let bv_inner = bv_clone.clone();
                let wv_inner = wv_load.clone();
                let m_stack_inner = m_stack_load.clone();
                let tw_inner = tw_load.clone();

                dialog.connect_response(move |d, response| {
                    if response == gtk::ResponseType::Accept {
                        if let Some(file) = d.file() {
                            if let Some(path) = file.path() {
                                let l = *lr_clone.borrow();
                                match std::fs::read_to_string(&path) {
                                    Ok(code) => {
                                        ev_clone.buffer.set_text(&code);
                                        ev_clone.update_gutter();

                                        // Auto-detect syntax mode from extension
                                        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                                            if ext.eq_ignore_ascii_case("py") {
                                                ev_clone.set_syntax_mode(SyntaxMode::Python);
                                                st_clone.borrow_mut().syntax_mode = "python".to_string();
                                                let _ = st_clone.borrow().save();
                                                Self::set_btn_content(&b_syn_clone, "format-text-code-symbolic", l.tr("syntax_python"));
                                            } else if ext.eq_ignore_ascii_case("ipynb") {
                                                ev_clone.set_syntax_mode(SyntaxMode::Jupyter);
                                                st_clone.borrow_mut().syntax_mode = "jupyter".to_string();
                                                let _ = st_clone.borrow().save();
                                                Self::set_btn_content(&b_syn_clone, "format-text-code-symbolic", l.tr("syntax_jupyter"));
                                            } else if ext.eq_ignore_ascii_case("kum") {
                                                ev_clone.set_syntax_mode(SyntaxMode::Kumir);
                                                st_clone.borrow_mut().syntax_mode = "kumir".to_string();
                                                let _ = st_clone.borrow().save();
                                                Self::set_btn_content(&b_syn_clone, "format-text-code-symbolic", l.tr("syntax_kumir"));
                                                let _ = bv_inner.sync_from_kumir(&code);
                                            }
                                        }

                                        let fname = path.file_name().and_then(|n| n.to_str()).unwrap_or("Algorithm");
                                        tw_inner.set_title(&format!("Pole — {}", fname));
                                        wv_inner.set_has_active_workspace(true);
                                        m_stack_inner.set_visible_child_name("workspace");

                                        let msg = l.tr("file_loaded").replace("{}", &path.display().to_string());
                                        con_clone.print_info(&msg);
                                    }
                                    Err(e) => {
                                        con_clone.print_error(&format!("Error reading file: {}", e));
                                    }
                                }
                            }
                        }
                    }
                    d.destroy();
                });
                dialog.show();
            })
        };

        // File Save closure
        let do_save_fn = {
            let win = window.clone();
            let ev = editor_view.clone();
            let con = console_view.clone();
            let lr = lang_ref.clone();
            let tw_save = title_widget.clone();
            Rc::new(move || {
                let lang = *lr.borrow();
                let dialog = gtk::FileChooserNative::new(
                    Some(lang.tr("dialog_save_title")),
                    Some(&win),
                    gtk::FileChooserAction::Save,
                    Some(lang.tr("save")),
                    Some(lang.tr("cancel")),
                );
                let filter_kum = gtk::FileFilter::new();
                filter_kum.set_name(Some(lang.tr("filter_kumir")));
                filter_kum.add_pattern("*.kum");
                dialog.add_filter(&filter_kum);

                let filter_py = gtk::FileFilter::new();
                filter_py.set_name(Some("Python (*.py)"));
                filter_py.add_pattern("*.py");
                dialog.add_filter(&filter_py);

                let filter_ipynb = gtk::FileFilter::new();
                filter_ipynb.set_name(Some("Jupyter Notebook (*.ipynb)"));
                filter_ipynb.add_pattern("*.ipynb");
                dialog.add_filter(&filter_ipynb);

                let filter_all = gtk::FileFilter::new();
                filter_all.set_name(Some(lang.tr("filter_all")));
                filter_all.add_pattern("*");
                dialog.add_filter(&filter_all);

                let ev_clone = ev.clone();
                let con_clone = con.clone();
                let lr_clone = lr.clone();
                let tw_inner = tw_save.clone();
                dialog.connect_response(move |d, response| {
                    if response == gtk::ResponseType::Accept {
                        if let Some(file) = d.file() {
                            if let Some(path) = file.path() {
                                let l = *lr_clone.borrow();
                                let start = ev_clone.buffer.start_iter();
                                let end = ev_clone.buffer.end_iter();
                                let text = ev_clone.buffer.text(&start, &end, false);
                                match std::fs::write(&path, text.as_str()) {
                                    Ok(_) => {
                                        let fname = path.file_name().and_then(|n| n.to_str()).unwrap_or("Algorithm");
                                        tw_inner.set_title(&format!("Pole — {}", fname));
                                        let msg = l.tr("file_saved").replace("{}", &path.display().to_string());
                                        con_clone.print_success(&msg);
                                    }
                                    Err(e) => {
                                        con_clone.print_error(&format!("Error saving file: {}", e));
                                    }
                                }
                            }
                        }
                    }
                    d.destroy();
                });
                dialog.show();
            })
        };

        // Connect menu actions
        {
            let load_fn = do_load_fn.clone();
            let pop = menu_popover.clone();
            btn_menu_load.connect_clicked(move |_| {
                pop.popdown();
                load_fn();
            });
        }
        {
            let save_fn = do_save_fn.clone();
            let pop = menu_popover.clone();
            btn_menu_save.connect_clicked(move |_| {
                pop.popdown();
                save_fn();
            });
        }
        {
            let reset_fn = do_reset_fn.clone();
            let pop = menu_popover.clone();
            btn_menu_reset.connect_clicked(move |_| {
                pop.popdown();
                reset_fn();
            });
        }
        {
            let step_back_fn = do_step_back_fn.clone();
            let pop = menu_popover.clone();
            btn_menu_step_back.connect_clicked(move |_| {
                pop.popdown();
                step_back_fn();
            });
        }
        {
            let ev = editor_view.clone();
            let b_syn = btn_menu_syntax.clone();
            let lr = lang_ref.clone();
            let st = app_settings.clone();
            let stat = status_label.clone();
            let con = console_view.clone();
            let pop = menu_popover.clone();
            btn_menu_syntax.connect_clicked(move |_| {
                pop.popdown();
                let cur = ev.syntax_mode();
                let next = match cur {
                    SyntaxMode::Kumir => SyntaxMode::Python,
                    SyntaxMode::Python => SyntaxMode::Jupyter,
                    SyntaxMode::Jupyter => SyntaxMode::Kumir,
                };
                ev.set_syntax_mode(next);
                st.borrow_mut().syntax_mode = next.as_str().to_string();
                let _ = st.borrow().save();

                let lang = *lr.borrow();
                let label = match next {
                    SyntaxMode::Kumir => lang.tr("syntax_kumir"),
                    SyntaxMode::Python => lang.tr("syntax_python"),
                    SyntaxMode::Jupyter => lang.tr("syntax_jupyter"),
                };
                Self::set_btn_content(&b_syn, "format-text-code-symbolic", label);

                let notice = match next {
                    SyntaxMode::Kumir => if lang.is_en() { "Switched editor syntax to KuMir" } else { "Синтаксис редактора переключён на КуМир" },
                    SyntaxMode::Python => if lang.is_en() { "Switched editor syntax to Python" } else { "Синтаксис редактора переключён на Python" },
                    SyntaxMode::Jupyter => if lang.is_en() { "Switched editor syntax to Jupyter" } else { "Синтаксис редактора переключён на Jupyter" },
                };
                stat.set_text(notice);
                con.print_info(notice);
            });
        }
        {
            let con = console_view.clone();
            let pop = menu_popover.clone();
            btn_menu_python.connect_clicked(move |_| {
                pop.popdown();
                con.switch_to_python();
            });
        }
        {
            let win = window.clone();
            let ev = editor_view.clone();
            let kb = keybindings.clone();
            let ut = update_tooltips.clone();
            let st = app_settings.clone();
            let pop = menu_popover.clone();
            let lr = lang_ref.clone();
            let upd_lang = update_ui_language.clone();

            btn_menu_settings.connect_clicked(move |_| {
                pop.popdown();
                let lr_inner = lr.clone();
                let upd_inner = upd_lang.clone();
                let st_inner = st.clone();
                let on_lang_changed = Rc::new(move || {
                    *lr_inner.borrow_mut() = Language::from_code(&st_inner.borrow().language);
                    upd_inner();
                });
                SettingsDialog::show(&win, &ev, &kb, ut.clone(), &st, on_lang_changed);
            });
        }
        {
            let win = window.clone();
            let ev = editor_view.clone();
            let kb = keybindings.clone();
            let ut = update_tooltips.clone();
            let st = app_settings.clone();
            let pop = menu_popover.clone();
            let lr = lang_ref.clone();
            let upd_lang = update_ui_language.clone();

            btn_menu_extensions.connect_clicked(move |_| {
                pop.popdown();
                let lr_inner = lr.clone();
                let upd_inner = upd_lang.clone();
                let st_inner = st.clone();
                let on_lang_changed = Rc::new(move || {
                    *lr_inner.borrow_mut() = Language::from_code(&st_inner.borrow().language);
                    upd_inner();
                });
                SettingsDialog::show_extensions(&win, &ev, &kb, ut.clone(), &st, on_lang_changed);
            });
        }
        {
            let win = window.clone();
            let pop = menu_popover.clone();
            let lr = lang_ref.clone();
            btn_menu_about.connect_clicked(move |_| {
                pop.popdown();
                let lang = *lr.borrow();
                let about = adw::AboutDialog::builder()
                    .application_name("Pole")
                    .developer_name(lang.tr("about_devs"))
                    .version(env!("CARGO_PKG_VERSION"))
                    .comments(lang.tr("about_comments"))
                    .website("https://github.com/NeooMir/Pole")
                    .issue_url("https://github.com/NeooMir/Pole/issues")
                    .license_type(gtk::License::MitX11)
                    .application_icon("io.github.NeooMir.Pole")
                    .copyright("© 2026 Pole")
                    .build();
                about.present(Some(&win));
            });
        }
        {
            let win = window.clone();
            let pop = menu_popover.clone();
            let lr = lang_ref.clone();
            btn_menu_docs.connect_clicked(move |_| {
                pop.popdown();
                let lang = *lr.borrow();
                DocsWindow::show(&win, lang);
            });
        }

        // HeaderBar assembly: Primary controls only
        let header = adw::HeaderBar::new();
        header.set_title_widget(Some(&title_widget));

        let left_controls = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        left_controls.append(&btn_home);
        left_controls.append(&btn_run);
        left_controls.append(&btn_step);
        header.pack_start(&left_controls);

        header.pack_end(&btn_menu);

        // Field size button handlers
        {
            let f = field.clone();
            let fv = field_view.clone();
            btn_clear_walls.connect_clicked(move |_| {
                let mut field_mut = f.borrow_mut();
                for row in field_mut.h_walls.iter_mut() {
                    row.fill(false);
                }
                for row in field_mut.v_walls.iter_mut() {
                    row.fill(false);
                }
                fv.widget.queue_draw();
            });
        }

        {
            let f = field.clone();
            let fv = field_view.clone();
            btn_clear_paint.connect_clicked(move |_| {
                let mut field_mut = f.borrow_mut();
                for row in field_mut.painted.iter_mut() {
                    row.fill(false);
                }
                for row in field_mut.initial_painted.iter_mut() {
                    row.fill(false);
                }
                fv.widget.queue_draw();
            });
        }

        {
            let f = field.clone();
            let fv = field_view.clone();
            let sync = sync_performer_ui.clone();
            btn_size_10.connect_clicked(move |_| {
                f.borrow_mut().resize(10, 10);
                fv.widget.queue_draw();
                sync();
            });
        }

        {
            let f = field.clone();
            let fv = field_view.clone();
            let sync = sync_performer_ui.clone();
            btn_size_15.connect_clicked(move |_| {
                f.borrow_mut().resize(15, 15);
                fv.widget.queue_draw();
                sync();
            });
        }

        {
            let f = field.clone();
            let fv = field_view.clone();
            let sync = sync_performer_ui.clone();
            btn_size_20.connect_clicked(move |_| {
                f.borrow_mut().resize(20, 20);
                fv.widget.queue_draw();
                sync();
            });
        }

        // Canvas Stack: Robot Field ↔ Turtle Canvas (switched by performer selector)
        let canvas_stack = gtk::Stack::new();
        canvas_stack.set_transition_type(gtk::StackTransitionType::Crossfade);
        canvas_stack.set_transition_duration(120);
        canvas_stack.set_vexpand(true);
        canvas_stack.set_hexpand(true);
        canvas_stack.add_named(&field_view.widget, Some("robot"));
        canvas_stack.add_named(&turtle_view.widget, Some("turtle"));
        // Start on robot page
        canvas_stack.set_visible_child_name("robot");

        // Right side: Field + Field Tools + Console View
        let right_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
        right_box.append(&field_tools_box);
        right_box.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        right_box.append(&canvas_stack);
        right_box.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        right_box.append(&console_view.container);

        // Left Side: Mode Switcher (KuMir Code vs Scratch Blocks) + Stack
        let left_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
        left_box.set_vexpand(true);
        left_box.set_hexpand(true);

        let editor_mode_box = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        editor_mode_box.set_margin_start(8);
        editor_mode_box.set_margin_end(8);
        editor_mode_box.set_margin_top(4);
        editor_mode_box.set_margin_bottom(4);
        editor_mode_box.append(&btn_mode_text);
        editor_mode_box.append(&btn_mode_blocks);

        let editor_stack = gtk::Stack::new();
        editor_stack.set_transition_type(gtk::StackTransitionType::Crossfade);
        editor_stack.set_transition_duration(120);
        editor_stack.set_vexpand(true);
        editor_stack.set_hexpand(true);
        editor_stack.add_named(&editor_view.container, Some("text"));
        editor_stack.add_named(&blocks_view.container, Some("blocks"));
        editor_stack.set_visible_child_name("text");

        left_box.append(&editor_mode_box);
        left_box.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        left_box.append(&editor_stack);

        // Split Paned: Left (Editor / Scratch Blocks) on left, Field + Console on right
        let paned = gtk::Paned::new(gtk::Orientation::Horizontal);
        paned.set_start_child(Some(&left_box));
        paned.set_end_child(Some(&right_box));
        paned.set_position(580);
        paned.set_shrink_start_child(false);
        paned.set_shrink_end_child(false);

        // Mode Switcher Connections
        {
            let stack = editor_stack.clone();
            btn_mode_text.connect_toggled(move |btn| {
                if btn.is_active() {
                    stack.set_visible_child_name("text");
                }
            });
        }
        {
            let stack = editor_stack.clone();
            let bv = blocks_view.clone();
            let ev = editor_view.clone();
            btn_mode_blocks.connect_toggled(move |btn| {
                if btn.is_active() {
                    let start = ev.buffer.start_iter();
                    let end = ev.buffer.end_iter();
                    let text = ev.buffer.text(&start, &end, false).to_string();
                    let trimmed = text.trim();
                    if !trimmed.is_empty() && (trimmed.contains("алг") || trimmed.contains("вправо") || trimmed.contains("нц")) {
                        let _ = bv.sync_from_kumir(&text);
                    }
                    stack.set_visible_child_name("blocks");
                }
            });
        }

        // Bottom status bar
        let status_box = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        status_box.set_margin_start(10);
        status_box.set_margin_end(10);
        status_box.set_margin_top(4);
        status_box.set_margin_bottom(4);
        status_box.append(&status_label);

        // Window root container
        let root_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root_box.append(&header);
        root_box.append(&paned);
        root_box.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        root_box.append(&status_box);

        main_stack.add_named(&root_box, Some("workspace"));
        main_stack.set_visible_child_name("welcome");

        window.set_content(Some(&main_stack));

        // Project Creation Logic from Welcome Screen
        let apply_project_fn = {
            let ev = editor_view.clone();
            let b_syn = btn_menu_syntax.clone();
            let lr = lang_ref.clone();
            let st = app_settings.clone();
            let tw = title_widget.clone();
            let stat = status_label.clone();
            let con = console_view.clone();
            let m_stack = main_stack.clone();
            let wv = welcome_view.clone();
            let b_perf_robot = btn_performer_robot.clone();
            let b_perf_turtle = btn_performer_turtle.clone();
            let do_reset = do_reset_fn.clone();

            Rc::new(move |proj_type: ProjectType, name: String| {
                let lang = *lr.borrow();
                let full_title = format!("Pole — {}.{}", name, proj_type.file_extension());
                tw.set_title(&full_title);

                match proj_type {
                    ProjectType::KumirRobot => {
                        b_perf_robot.set_active(true);
                        ev.set_syntax_mode(SyntaxMode::Kumir);
                        st.borrow_mut().syntax_mode = "kumir".to_string();
                        let _ = st.borrow().save();
                        Self::set_btn_content(&b_syn, "format-text-code-symbolic", lang.tr("syntax_kumir"));
                        ev.buffer.set_text(proj_type.starter_code());
                        ev.update_gutter();
                        ev.rehighlight();
                    }
                    ProjectType::PythonRobot => {
                        b_perf_robot.set_active(true);
                        ev.set_syntax_mode(SyntaxMode::Python);
                        st.borrow_mut().syntax_mode = "python".to_string();
                        let _ = st.borrow().save();
                        Self::set_btn_content(&b_syn, "format-text-code-symbolic", lang.tr("syntax_python"));
                        ev.buffer.set_text(proj_type.starter_code());
                        ev.update_gutter();
                        ev.rehighlight();
                    }
                    ProjectType::PythonTurtle => {
                        b_perf_turtle.set_active(true);
                        ev.set_syntax_mode(SyntaxMode::Python);
                        st.borrow_mut().syntax_mode = "python".to_string();
                        let _ = st.borrow().save();
                        Self::set_btn_content(&b_syn, "format-text-code-symbolic", lang.tr("syntax_python"));
                        ev.buffer.set_text(proj_type.starter_code());
                        ev.update_gutter();
                        ev.rehighlight();
                    }
                    ProjectType::JupyterNotebook => {
                        b_perf_robot.set_active(true);
                        ev.set_syntax_mode(SyntaxMode::Jupyter);
                        st.borrow_mut().syntax_mode = "jupyter".to_string();
                        let _ = st.borrow().save();
                        Self::set_btn_content(&b_syn, "format-text-code-symbolic", lang.tr("syntax_jupyter"));
                        ev.buffer.set_text(proj_type.starter_code());
                        ev.update_gutter();
                        ev.rehighlight();
                    }
                }

                do_reset();
                wv.set_has_active_workspace(true);
                m_stack.set_visible_child_name("workspace");

                let notice = if lang.is_en() {
                    format!("Created project '{}.{}'", name, proj_type.file_extension())
                } else {
                    format!("Создан проект '{}.{}'", name, proj_type.file_extension())
                };
                stat.set_text(&notice);
                con.print_info(&notice);
            })
        };

        {
            let apply = apply_project_fn.clone();
            let wv = welcome_view.clone();
            welcome_view.btn_create.connect_clicked(move |_| {
                apply(wv.selected_project_type(), wv.project_name());
            });
        }
        {
            let apply = apply_project_fn.clone();
            let wv = welcome_view.clone();
            welcome_view.name_entry.connect_entry_activated(move |_| {
                apply(wv.selected_project_type(), wv.project_name());
            });
        }
        {
            let apply = apply_project_fn.clone();
            let wv = welcome_view.clone();
            welcome_view.row_quick_kumir.connect_activated(move |_| {
                apply(ProjectType::KumirRobot, wv.project_name());
            });
        }
        {
            let apply = apply_project_fn.clone();
            let wv = welcome_view.clone();
            welcome_view.row_quick_py_robot.connect_activated(move |_| {
                apply(ProjectType::PythonRobot, wv.project_name());
            });
        }
        {
            let apply = apply_project_fn.clone();
            let wv = welcome_view.clone();
            welcome_view.row_quick_py_turtle.connect_activated(move |_| {
                apply(ProjectType::PythonTurtle, wv.project_name());
            });
        }
        {
            let apply = apply_project_fn.clone();
            let wv = welcome_view.clone();
            welcome_view.row_quick_jupyter.connect_activated(move |_| {
                apply(ProjectType::JupyterNotebook, wv.project_name());
            });
        }
        {
            let load_fn = do_load_fn.clone();
            welcome_view.btn_open.connect_clicked(move |_| {
                load_fn();
            });
        }
        {
            let m_stack = main_stack.clone();
            welcome_view.btn_back.connect_clicked(move |_| {
                m_stack.set_visible_child_name("workspace");
            });
        }
        {
            let m_stack = main_stack.clone();
            btn_home.connect_clicked(move |_| {
                m_stack.set_visible_child_name("welcome");
            });
        }
        {
            let m_stack = main_stack.clone();
            let pop = menu_popover.clone();
            btn_menu_home.connect_clicked(move |_| {
                pop.popdown();
                m_stack.set_visible_child_name("welcome");
            });
        }

        // Performer switcher: Robot ↔ Turtle
        // Only wired if turtle plugin is available - otherwise btn_performer_robot/turtle
        // remain hidden and this is a no-op
        {
            let stack = canvas_stack.clone();
            let btn_clear_walls_ref = btn_clear_walls.clone();
            let btn_clear_paint_ref = btn_clear_paint.clone();
            let btn_size_10_ref = btn_size_10.clone();
            let btn_size_15_ref = btn_size_15.clone();
            let btn_size_20_ref = btn_size_20.clone();
            let lbl_field_ref = lbl_field.clone();
            let tw = title_widget.clone();
            let stat = status_label.clone();
            let ev_robot = editor_view.clone();
            let b_syn_robot = btn_menu_syntax.clone();
            let lr_robot = lang_ref.clone();
            let b_m_blocks_robot = btn_mode_blocks.clone();

            btn_performer_robot.connect_toggled(move |btn| {
                if btn.is_active() {
                    stack.set_visible_child_name("robot");
                    // Show robot-specific toolbar controls
                    btn_clear_walls_ref.set_visible(true);
                    btn_clear_paint_ref.set_visible(true);
                    btn_size_10_ref.set_visible(true);
                    btn_size_15_ref.set_visible(true);
                    btn_size_20_ref.set_visible(true);
                    lbl_field_ref.set_visible(true);
                    b_m_blocks_robot.set_sensitive(true);
                    tw.set_subtitle("КуМир Робот");
                    stat.set_text("Исполнитель: Робот");

                    let start = ev_robot.buffer.start_iter();
                    let end = ev_robot.buffer.end_iter();
                    let current_text = ev_robot.buffer.text(&start, &end, false).to_string();
                    let trimmed = current_text.trim();
                    if trimmed.is_empty() || trimmed.starts_with("# Черепаха") {
                        let lang = *lr_robot.borrow();
                        ev_robot.set_syntax_mode(SyntaxMode::Kumir);
                        Self::set_btn_content(&b_syn_robot, "format-text-code-symbolic", lang.tr("syntax_kumir"));
                        ev_robot.buffer.set_text("алг\nнач\n  \nкон");
                        ev_robot.rehighlight();
                    }
                }
            });
        }
        {
            let stack = canvas_stack.clone();
            let btn_clear_walls_ref = btn_clear_walls.clone();
            let btn_clear_paint_ref = btn_clear_paint.clone();
            let btn_size_10_ref = btn_size_10.clone();
            let btn_size_15_ref = btn_size_15.clone();
            let btn_size_20_ref = btn_size_20.clone();
            let lbl_field_ref = lbl_field.clone();
            let ev = editor_view.clone();
            let tw = title_widget.clone();
            let stat = status_label.clone();
            let turtle_view_ref = turtle_view.clone();
            let b_syn_turtle = btn_menu_syntax.clone();
            let lr_turtle = lang_ref.clone();
            let b_m_text_turtle = btn_mode_text.clone();
            let b_m_blocks_turtle = btn_mode_blocks.clone();
            let e_stack_turtle = editor_stack.clone();

            btn_performer_turtle.connect_toggled(move |btn| {
                if btn.is_active() {
                    stack.set_visible_child_name("turtle");
                    // Hide robot-specific toolbar controls
                    btn_clear_walls_ref.set_visible(false);
                    btn_clear_paint_ref.set_visible(false);
                    btn_size_10_ref.set_visible(false);
                    btn_size_15_ref.set_visible(false);
                    btn_size_20_ref.set_visible(false);
                    lbl_field_ref.set_visible(false);
                    tw.set_subtitle("Черепаха");
                    stat.set_text("Исполнитель: Черепаха");

                    // For Turtle, activate text code mode and disable blocks
                    b_m_text_turtle.set_active(true);
                    e_stack_turtle.set_visible_child_name("text");
                    b_m_blocks_turtle.set_sensitive(false);

                    // Switch syntax mode to Python for Turtle
                    let lang = *lr_turtle.borrow();
                    ev.set_syntax_mode(SyntaxMode::Python);
                    Self::set_btn_content(&b_syn_turtle, "format-text-code-symbolic", lang.tr("syntax_python"));

                    // Insert boilerplate template into editor if editor is empty or still has default KuMir stub
                    let start = ev.buffer.start_iter();
                    let end = ev.buffer.end_iter();
                    let current_text = ev.buffer.text(&start, &end, false).to_string();
                    let trimmed = current_text.trim();
                    let is_blank_or_default = trimmed.is_empty()
                        || trimmed == "алг\nнач\nкон"
                        || trimmed == "алг\nнач\n  \nкон"
                        || trimmed.starts_with("алг\nнач\n  | Напишите")
                        || trimmed.starts_with("# Черепаха");

                    if is_blank_or_default {
                        let template = r#"# Черепаха: программа на Python
# Доступные команды:
#   вперёд(шаги) / forward(steps)
#   назад(шаги) / backward(steps)
#   влево(угол) / turn_left(deg)
#   вправо(угол) / turn_right(deg)
#   опустить_хвост() / pen_down()
#   поднять_хвост() / pen_up()
#   очистить_холст() / clear()
#   домой() / home()

# Рисуем квадрат со стороной 100:
for _ in range(4):
    вперёд(100)
    вправо(90)
"#;
                        ev.buffer.set_text(template);
                        ev.rehighlight();
                    }

                    // Refresh turtle canvas
                    turtle_view_ref.widget.queue_draw();
                }
            });
        }

        // Step function closure
        let do_step_fn = {
            let vm_clone = vm.clone();
            let f_clone = field.clone();
            let ev_clone = editor_view.clone();
            let fv_clone = field_view.clone();
            let con_clone = console_view.clone();
            let stat_clone = status_label.clone();
            let lr_clone = lang_ref.clone();
            Rc::new(move || -> StepResult {
                Self::do_step(
                    &vm_clone,
                    &f_clone,
                    &ev_clone,
                    &fv_clone,
                    &con_clone,
                    &stat_clone,
                    *lr_clone.borrow(),
                )
            })
        };

        // Connect Step Button
        {
            let s_fn = do_step_fn.clone();
            btn_step.connect_clicked(move |_| {
                let _ = s_fn();
            });
        }

        // Connect Run / Pause Button (supports both KuMir & Python execution)
        {
            let is_r = is_running.clone();
            let b_run = btn_run.clone();
            let s_fn = do_step_fn.clone();
            let con = console_view.clone();
            let vm_ref = vm.clone();
            let ev_ref = editor_view.clone();
            let lr = lang_ref.clone();
            let stat = status_label.clone();
            let fv = field_view.clone();
            let tv = turtle_view.clone();
            let b_perf_turtle_run = btn_performer_turtle.clone();
            let b_syn_run = btn_menu_syntax.clone();

            btn_run.connect_clicked(move |_| {
                let lang = *lr.borrow();
                let cur_syntax = ev_ref.syntax_mode();
                let is_turtle_active = b_perf_turtle_run.is_active();
                let should_run_python = cur_syntax == SyntaxMode::Python || cur_syntax == SyntaxMode::Jupyter || is_turtle_active;

                if is_turtle_active && cur_syntax == SyntaxMode::Kumir {
                    ev_ref.set_syntax_mode(SyntaxMode::Python);
                    Self::set_btn_content(&b_syn_run, "format-text-code-symbolic", lang.tr("syntax_python"));
                }

                // -----------------------------------------------------------
                // Python Execution Mode
                // -----------------------------------------------------------
                if should_run_python {
                    let mut running = is_r.borrow_mut();
                    if *running {
                        *running = false;
                        Self::set_btn_content(&b_run, "media-playback-start-symbolic", lang.tr("run"));
                        stat.set_text(lang.tr("status_ready"));
                        return;
                    }

                    *running = true;
                    Self::set_btn_content(&b_run, "media-playback-pause-symbolic", lang.tr("pause"));
                    stat.set_text(lang.tr("python_run_started"));
                    con.print_info(lang.tr("python_run_started"));

                    let start = ev_ref.buffer.start_iter();
                    let end = ev_ref.buffer.end_iter();
                    let py_code = ev_ref.buffer.text(&start, &end, false).to_string();

                    let (sender, receiver) = std::sync::mpsc::channel();
                    let full_script = crate::lang::python_runtime::PythonRuntime::wrap_user_script(&py_code);

                    thread::spawn(move || {
                        let mut cmd = crate::lang::python_runtime::PythonRuntime::create_command();
                        let output = cmd
                            .arg("-c")
                            .arg(&full_script)
                            .output();

                        let res = match output {
                            Ok(out) => {
                                let stdout_str = String::from_utf8_lossy(&out.stdout).to_string();
                                let stderr_str = String::from_utf8_lossy(&out.stderr).to_string();
                                Ok((stdout_str, stderr_str))
                            }
                            Err(e) => Err(e.to_string()),
                        };
                        let _ = sender.send(res);
                    });

                    let is_r_loop = is_r.clone();
                    let b_run_loop = b_run.clone();
                    let con_loop = con.clone();
                    let stat_loop = stat.clone();
                    let lr_loop = lr.clone();
                    let fv_loop = fv.clone();
                    let tv_loop = tv.clone();

                    glib::timeout_add_local(Duration::from_millis(50), move || {
                        match receiver.try_recv() {
                            Ok(result) => {
                                let lang_inner = *lr_loop.borrow();
                                *is_r_loop.borrow_mut() = false;
                                Self::set_btn_content(&b_run_loop, "media-playback-start-symbolic", lang_inner.tr("run"));
                                fv_loop.widget.queue_draw();
                                tv_loop.widget.queue_draw();

                                match result {
                                    Ok((stdout_str, stderr_str)) => {
                                        if !stdout_str.is_empty() {
                                            con_loop.print_info(&stdout_str);
                                        }
                                        if !stderr_str.is_empty() {
                                            con_loop.print_error(&stderr_str);
                                            stat_loop.set_text(&format!("Python error: {}", stderr_str.lines().last().unwrap_or("Error")));
                                        } else {
                                            con_loop.print_info(lang_inner.tr("python_run_done"));
                                            stat_loop.set_text(lang_inner.tr("python_run_done"));
                                        }
                                    }
                                    Err(e) => {
                                        con_loop.print_error(&format!("Failed to execute python: {}", e));
                                        stat_loop.set_text(&format!("Execution failed: {}", e));
                                    }
                                }
                                glib::ControlFlow::Break
                            }
                            Err(std::sync::mpsc::TryRecvError::Empty) => {
                                if !*is_r_loop.borrow() {
                                    glib::ControlFlow::Break
                                } else {
                                    glib::ControlFlow::Continue
                                }
                            }
                            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                                *is_r_loop.borrow_mut() = false;
                                glib::ControlFlow::Break
                            }
                        }
                    });
                    return;
                }

                // -----------------------------------------------------------
                // KuMir Execution Mode
                // -----------------------------------------------------------
                let mut running = is_r.borrow_mut();
                if *running {
                    *running = false;
                    Self::set_btn_content(&b_run, "media-playback-start-symbolic", lang.tr("run"));
                    return;
                }

                // If starting fresh
                if vm_ref.borrow().is_none() {
                    let start = ev_ref.buffer.start_iter();
                    let end = ev_ref.buffer.end_iter();
                    let code = ev_ref.buffer.text(&start, &end, false);
                    con.print_info(lang.tr("compiling"));
                    match compile_source(code.as_str()) {
                        Ok(compiled_vm) => {
                            *vm_ref.borrow_mut() = Some(compiled_vm);
                        }
                        Err(e) => {
                            let prefix = if lang.is_en() { "Compilation error" } else { "Ошибка компиляции" };
                            let err_msg = format!("{}: {}", prefix, e);
                            con.print_error(&err_msg);
                            stat.set_text(&err_msg);
                            *running = false;
                            Self::set_btn_content(&b_run, "media-playback-start-symbolic", lang.tr("run"));
                            return;
                        }
                    }
                }

                *running = true;
                Self::set_btn_content(&b_run, "media-playback-pause-symbolic", lang.tr("pause"));
                drop(running);

                let is_r_loop = is_r.clone();
                let b_run_loop = b_run.clone();
                let s_fn_loop = s_fn.clone();
                let lr_loop = lr.clone();

                glib::timeout_add_local(Duration::from_millis(60), move || {
                    if !*is_r_loop.borrow() {
                        return glib::ControlFlow::Break;
                    }
                    let res = s_fn_loop();
                    match res {
                        StepResult::Finished | StepResult::Error { .. } => {
                            let lang_inner = *lr_loop.borrow();
                            *is_r_loop.borrow_mut() = false;
                            Self::set_btn_content(
                                &b_run_loop,
                                "media-playback-start-symbolic",
                                lang_inner.tr("run"),
                            );
                            glib::ControlFlow::Break
                        }
                        _ => glib::ControlFlow::Continue,
                    }
                });
            });
        }

        // Global Keybindings Controller
        let key_controller = gtk::EventControllerKey::new();
        {
            let kb_cfg = keybindings.clone();
            let b_run = btn_run.clone();
            let b_step = btn_step.clone();
            let load_fn = do_load_fn.clone();
            let save_fn = do_save_fn.clone();
            let r_fn = do_reset_fn.clone();
            let back_fn = do_step_back_fn.clone();
            let win_f1 = window.clone();
            let lr_f1 = lang_ref.clone();

            key_controller.connect_key_pressed(move |_, keyval, _keycode, state| {
                if keyval == gdk::Key::F1 {
                    DocsWindow::show(&win_f1, *lr_f1.borrow());
                    return glib::Propagation::Stop;
                }
                let cfg = kb_cfg.borrow();
                if cfg.run.matches(keyval, state) {
                    b_run.emit_clicked();
                    return glib::Propagation::Stop;
                }
                if cfg.step.matches(keyval, state) {
                    b_step.emit_clicked();
                    return glib::Propagation::Stop;
                }
                if cfg.reset.matches(keyval, state) {
                    r_fn();
                    return glib::Propagation::Stop;
                }
                if cfg.load.matches(keyval, state) {
                    load_fn();
                    return glib::Propagation::Stop;
                }
                if cfg.save.matches(keyval, state) {
                    save_fn();
                    return glib::Propagation::Stop;
                }
                // Ctrl+Z or Alt+Left for Step Back
                if (state.contains(gdk::ModifierType::CONTROL_MASK) && (keyval == gdk::Key::z || keyval == gdk::Key::Z))
                    || (state.contains(gdk::ModifierType::ALT_MASK) && keyval == gdk::Key::Left) {
                    back_fn();
                    return glib::Propagation::Stop;
                }
                glib::Propagation::Proceed
            });
        }
        window.add_controller(key_controller);

        PluginEngine::global().lock().unwrap().load_auto_start_plugins();

        window.connect_close_request(|_| {
            PluginEngine::global().lock().unwrap().stop_all();
            glib::Propagation::Proceed
        });

        Self { window }
    }

    fn do_step(
        vm: &Rc<RefCell<Option<VirtualMachine>>>,
        field: &Rc<RefCell<RobotField>>,
        editor_view: &Rc<EditorView>,
        field_view: &Rc<RobotFieldView>,
        console_view: &Rc<ConsoleView>,
        status_label: &gtk::Label,
        lang: Language,
    ) -> StepResult {
        let mut vm_mut = vm.borrow_mut();
        if vm_mut.is_none() {
            let start = editor_view.buffer.start_iter();
            let end = editor_view.buffer.end_iter();
            let code = editor_view.buffer.text(&start, &end, false);
            console_view.print_info(lang.tr("compiling"));
            match compile_source(code.as_str()) {
                Ok(compiled_vm) => {
                    *vm_mut = Some(compiled_vm);
                }
                Err(e) => {
                    let prefix = if lang.is_en() { "Compilation error" } else { "Ошибка компиляции" };
                    console_view.print_error(&format!("{}: {}", prefix, e));
                    status_label.set_text(lang.tr("status_compile_err"));
                    return StepResult::Error {
                        message: e,
                        line: 0,
                    };
                }
            }
        }

        let vm_instance = vm_mut.as_mut().unwrap();
        let res = {
            let mut f = field.borrow_mut();
            vm_instance.step(&mut f)
        };

        editor_view.update_marginalia(vm_instance.marginalia());
        field_view.widget.queue_draw();

        let prefix_step = if lang.is_en() { "Step" } else { "Шаг" };
        let _prefix_pause = if lang.is_en() { "Pause" } else { "Пауза" };
        let prefix_finished = if lang.is_en() { "Program finished" } else { "Программа завершена" };
        let prefix_err = if lang.is_en() { "Runtime error" } else { "Ошибка выполнения" };

        match &res {
            StepResult::Stepped { line } | StepResult::RobotMoved { line } => {
                editor_view.highlight_line(Some(*line));
                let line_str = format!("{}: {}", prefix_step, line);
                status_label.set_text(&line_str);
            }
            StepResult::Output(text) => {
                console_view.print_output(text);
            }
            StepResult::Finished => {
                editor_view.highlight_line(None);
                status_label.set_text(prefix_finished);
                console_view.print_success(prefix_finished);
            }
            StepResult::Error { message, line } => {
                editor_view.highlight_line(Some(*line));
                let err_msg = format!("{} ({} {}): {}", prefix_err, if lang.is_en() { "line" } else { "строка" }, line, message);
                status_label.set_text(&err_msg);
                console_view.print_error(&err_msg);
            }
        }

        res
    }
}
