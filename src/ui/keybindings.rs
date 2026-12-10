use adw::prelude::*;
use gtk::gdk;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shortcut {
    pub key: gdk::Key,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

fn normalize_layout_char(c: char) -> char {
    match c.to_lowercase().next().unwrap_or(c) {
        'й' => 'q',
        'ц' => 'w',
        'у' => 'e',
        'к' => 'r',
        'е' => 't',
        'н' => 'y',
        'г' => 'u',
        'ш' => 'i',
        'щ' => 'o',
        'з' => 'p',
        'х' => '[',
        'ъ' => ']',
        'ф' => 'a',
        'ы' => 's',
        'в' => 'd',
        'а' => 'f',
        'п' => 'g',
        'р' => 'h',
        'о' => 'j',
        'л' => 'k',
        'д' => 'l',
        'ж' => ';',
        'э' => '\'',
        'я' => 'z',
        'ч' => 'x',
        'с' => 'c',
        'м' => 'v',
        'и' => 'b',
        'т' => 'n',
        'ь' => 'm',
        'б' => ',',
        'ю' => '.',
        'ё' => '`',
        other => other,
    }
}

pub fn keys_equivalent_across_layouts(expected: gdk::Key, actual: gdk::Key) -> bool {
    if expected.to_lower() == actual.to_lower() {
        return true;
    }
    if let (Some(ec), Some(ac)) = (expected.to_unicode(), actual.to_unicode()) {
        return normalize_layout_char(ec) == normalize_layout_char(ac);
    }
    false
}

impl Shortcut {
    pub fn new(key: gdk::Key, ctrl: bool, shift: bool, alt: bool) -> Self {
        Self { key, ctrl, shift, alt }
    }

    pub fn to_display_string(&self) -> String {
        let mut parts = Vec::new();
        if self.ctrl {
            parts.push("Ctrl");
        }
        if self.alt {
            parts.push("Alt");
        }
        if self.shift {
            parts.push("Shift");
        }
        let key_name = Self::key_to_name(self.key);
        parts.push(&key_name);
        parts.join(" + ")
    }

    pub fn to_config_string(&self) -> String {
        let mut parts = Vec::new();
        if self.ctrl {
            parts.push("Ctrl");
        }
        if self.alt {
            parts.push("Alt");
        }
        if self.shift {
            parts.push("Shift");
        }
        let key_name = Self::key_to_name(self.key);
        parts.push(&key_name);
        parts.join("+")
    }

    pub fn key_to_name(key: gdk::Key) -> String {
        match key {
            gdk::Key::F1 => "F1".to_string(),
            gdk::Key::F2 => "F2".to_string(),
            gdk::Key::F3 => "F3".to_string(),
            gdk::Key::F4 => "F4".to_string(),
            gdk::Key::F5 => "F5".to_string(),
            gdk::Key::F6 => "F6".to_string(),
            gdk::Key::F7 => "F7".to_string(),
            gdk::Key::F8 => "F8".to_string(),
            gdk::Key::F9 => "F9".to_string(),
            gdk::Key::F10 => "F10".to_string(),
            gdk::Key::F11 => "F11".to_string(),
            gdk::Key::F12 => "F12".to_string(),
            gdk::Key::_0 | gdk::Key::KP_0 => "0".to_string(),
            gdk::Key::_1 | gdk::Key::KP_1 => "1".to_string(),
            gdk::Key::_2 | gdk::Key::KP_2 => "2".to_string(),
            gdk::Key::_3 | gdk::Key::KP_3 => "3".to_string(),
            gdk::Key::_4 | gdk::Key::KP_4 => "4".to_string(),
            gdk::Key::_5 | gdk::Key::KP_5 => "5".to_string(),
            gdk::Key::_6 | gdk::Key::KP_6 => "6".to_string(),
            gdk::Key::_7 | gdk::Key::KP_7 => "7".to_string(),
            gdk::Key::_8 | gdk::Key::KP_8 => "8".to_string(),
            gdk::Key::_9 | gdk::Key::KP_9 => "9".to_string(),
            gdk::Key::Return => "Enter".to_string(),
            gdk::Key::space => "Space".to_string(),
            gdk::Key::BackSpace => "Backspace".to_string(),
            gdk::Key::Tab => "Tab".to_string(),
            gdk::Key::Delete => "Delete".to_string(),
            _ => {
                if let Some(ch) = key.to_unicode() {
                    if !ch.is_control() && ch != ' ' {
                        return normalize_layout_char(ch).to_uppercase().to_string();
                    }
                }
                if let Some(name) = key.name() {
                    let s = name.as_str();
                    if s.len() == 1 {
                        s.to_uppercase()
                    } else {
                        s.to_string()
                    }
                } else {
                    format!("{:?}", key)
                }
            }
        }
    }

    pub fn from_config_string(s: &str) -> Option<Self> {
        let parts: Vec<&str> = s.split('+').map(|p| p.trim()).collect();
        if parts.is_empty() {
            return None;
        }

        let mut ctrl = false;
        let mut shift = false;
        let mut alt = false;
        let mut key_str = "";

        for part in parts {
            match part.to_lowercase().as_str() {
                "ctrl" | "control" => ctrl = true,
                "shift" => shift = true,
                "alt" => alt = true,
                _ => key_str = part,
            }
        }

        if key_str.is_empty() {
            return None;
        }

        let key = match key_str.to_uppercase().as_str() {
            "F1" => gdk::Key::F1,
            "F2" => gdk::Key::F2,
            "F3" => gdk::Key::F3,
            "F4" => gdk::Key::F4,
            "F5" => gdk::Key::F5,
            "F6" => gdk::Key::F6,
            "F7" => gdk::Key::F7,
            "F8" => gdk::Key::F8,
            "F9" => gdk::Key::F9,
            "F10" => gdk::Key::F10,
            "F11" => gdk::Key::F11,
            "F12" => gdk::Key::F12,
            "0" => gdk::Key::_0,
            "1" => gdk::Key::_1,
            "2" => gdk::Key::_2,
            "3" => gdk::Key::_3,
            "4" => gdk::Key::_4,
            "5" => gdk::Key::_5,
            "6" => gdk::Key::_6,
            "7" => gdk::Key::_7,
            "8" => gdk::Key::_8,
            "9" => gdk::Key::_9,
            "ENTER" | "RETURN" => gdk::Key::Return,
            "SPACE" => gdk::Key::space,
            "BACKSPACE" => gdk::Key::BackSpace,
            "TAB" => gdk::Key::Tab,
            "DELETE" => gdk::Key::Delete,
            other => {
                if other.chars().count() == 1 {
                    let ch = normalize_layout_char(other.chars().next().unwrap());
                    gdk::Key::from_name(&ch.to_lowercase().to_string())
                        .or_else(|| gdk::Key::from_name(other))
                        .unwrap_or(gdk::Key::VoidSymbol)
                } else {
                    gdk::Key::from_name(other).unwrap_or(gdk::Key::VoidSymbol)
                }
            }
        };

        if key == gdk::Key::VoidSymbol {
            return None;
        }

        Some(Self { key, ctrl, shift, alt })
    }

    pub fn matches(&self, keyval: gdk::Key, state: gdk::ModifierType) -> bool {
        let ctrl_pressed = state.contains(gdk::ModifierType::CONTROL_MASK);
        let shift_pressed = state.contains(gdk::ModifierType::SHIFT_MASK);
        let alt_pressed = state.contains(gdk::ModifierType::ALT_MASK);

        if self.ctrl != ctrl_pressed || self.shift != shift_pressed || self.alt != alt_pressed {
            return false;
        }

        keys_equivalent_across_layouts(self.key, keyval)
    }
}

pub fn is_modifier_key(key: gdk::Key) -> bool {
    matches!(
        key,
        gdk::Key::Shift_L
            | gdk::Key::Shift_R
            | gdk::Key::Control_L
            | gdk::Key::Control_R
            | gdk::Key::Alt_L
            | gdk::Key::Alt_R
            | gdk::Key::Super_L
            | gdk::Key::Super_R
            | gdk::Key::Meta_L
            | gdk::Key::Meta_R
            | gdk::Key::ISO_Level3_Shift
            | gdk::Key::Caps_Lock
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InsertCommand {
    UseRobot,
    UseTurtle,
    AlgBlock,
    WhileLoop,
    RepeatLoop,
    ForLoop,
    IfBlock,
    ChooseBlock,
    InputStmt,
    OutputStmt,
}

impl InsertCommand {
    pub fn all() -> &'static [InsertCommand] {
        &[
            InsertCommand::UseRobot,
            InsertCommand::UseTurtle,
            InsertCommand::AlgBlock,
            InsertCommand::WhileLoop,
            InsertCommand::RepeatLoop,
            InsertCommand::ForLoop,
            InsertCommand::IfBlock,
            InsertCommand::ChooseBlock,
            InsertCommand::InputStmt,
            InsertCommand::OutputStmt,
        ]
    }

    pub fn config_key(&self) -> &'static str {
        match self {
            InsertCommand::UseRobot => "ins_robot",
            InsertCommand::UseTurtle => "ins_turtle",
            InsertCommand::AlgBlock => "ins_alg",
            InsertCommand::WhileLoop => "ins_while",
            InsertCommand::RepeatLoop => "ins_repeat",
            InsertCommand::ForLoop => "ins_for",
            InsertCommand::IfBlock => "ins_if",
            InsertCommand::ChooseBlock => "ins_choose",
            InsertCommand::InputStmt => "ins_input",
            InsertCommand::OutputStmt => "ins_output",
        }
    }

    pub fn i18n_key(&self) -> &'static str {
        match self {
            InsertCommand::UseRobot => "sc_ins_robot",
            InsertCommand::UseTurtle => "sc_ins_turtle",
            InsertCommand::AlgBlock => "sc_ins_alg",
            InsertCommand::WhileLoop => "sc_ins_while",
            InsertCommand::RepeatLoop => "sc_ins_repeat",
            InsertCommand::ForLoop => "sc_ins_for",
            InsertCommand::IfBlock => "sc_ins_if",
            InsertCommand::ChooseBlock => "sc_ins_choose",
            InsertCommand::InputStmt => "sc_ins_input",
            InsertCommand::OutputStmt => "sc_ins_output",
        }
    }

    pub fn snippet(&self, is_python_like: bool) -> &'static str {
        if is_python_like {
            match self {
                InsertCommand::UseRobot => "from pole import robot\n$CURSOR",
                InsertCommand::UseTurtle => "from pole import turtle\n$CURSOR",
                InsertCommand::AlgBlock => "def main():\n    $CURSOR\n",
                InsertCommand::WhileLoop => "while $CURSOR:\n    \n",
                InsertCommand::RepeatLoop => "for _ in range($CURSOR):\n    \n",
                InsertCommand::ForLoop => "for i in range(1, $CURSOR):\n    \n",
                InsertCommand::IfBlock => "if $CURSOR:\n    \n",
                InsertCommand::ChooseBlock => "if $CURSOR:\n    pass\nelif :\n    pass\nelse:\n    pass\n",
                InsertCommand::InputStmt => "$CURSOR = input()",
                InsertCommand::OutputStmt => "print($CURSOR)",
            }
        } else {
            match self {
                InsertCommand::UseRobot => "использовать Робот\n$CURSOR",
                InsertCommand::UseTurtle => "использовать Черепаха\n$CURSOR",
                InsertCommand::AlgBlock => "алг $CURSOR\nнач\n  \nкон\n",
                InsertCommand::WhileLoop => "нц пока $CURSOR\n  \nкц\n",
                InsertCommand::RepeatLoop => "нц $CURSOR раз\n  \nкц\n",
                InsertCommand::ForLoop => "нц для $CURSOR от 1 до 10\n  \nкц\n",
                InsertCommand::IfBlock => "если $CURSOR то\n  \nвсе\n",
                InsertCommand::ChooseBlock => "выбор\n  при $CURSOR : \n  иначе \nвсе\n",
                InsertCommand::InputStmt => "ввод $CURSOR",
                InsertCommand::OutputStmt => "вывод $CURSOR",
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeybindingsConfig {
    pub run: Shortcut,
    pub step: Shortcut,
    pub reset: Shortcut,
    pub load: Shortcut,
    pub save: Shortcut,
    // KuMir / code command snippet bindings (never bound to Alt by default)
    pub ins_robot: Shortcut,
    pub ins_turtle: Shortcut,
    pub ins_alg: Shortcut,
    pub ins_while: Shortcut,
    pub ins_repeat: Shortcut,
    pub ins_for: Shortcut,
    pub ins_if: Shortcut,
    pub ins_choose: Shortcut,
    pub ins_input: Shortcut,
    pub ins_output: Shortcut,
    pub plugin_overrides: HashMap<String, Shortcut>,
}

impl Default for KeybindingsConfig {
    fn default() -> Self {
        Self {
            run: Shortcut::new(gdk::Key::F5, false, false, false),
            step: Shortcut::new(gdk::Key::F10, false, false, false),
            reset: Shortcut::new(gdk::Key::F8, false, false, false),
            load: Shortcut::new(gdk::Key::o, true, false, false),
            save: Shortcut::new(gdk::Key::s, true, false, false),
            ins_robot: Shortcut::new(gdk::Key::_1, true, false, false),
            ins_turtle: Shortcut::new(gdk::Key::_2, true, false, false),
            ins_alg: Shortcut::new(gdk::Key::_3, true, false, false),
            ins_while: Shortcut::new(gdk::Key::_4, true, false, false),
            ins_repeat: Shortcut::new(gdk::Key::_5, true, false, false),
            ins_for: Shortcut::new(gdk::Key::_6, true, false, false),
            ins_if: Shortcut::new(gdk::Key::_7, true, false, false),
            ins_choose: Shortcut::new(gdk::Key::_8, true, false, false),
            ins_input: Shortcut::new(gdk::Key::_9, true, false, false),
            ins_output: Shortcut::new(gdk::Key::_0, true, false, false),
            plugin_overrides: HashMap::new(),
        }
    }
}

impl KeybindingsConfig {
    pub fn config_path() -> PathBuf {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/home/vptr".to_string());
        let mut path = PathBuf::from(home);
        path.push(".config");
        path.push("neomir");
        fs::create_dir_all(&path).ok();
        path.push("keybindings.conf");
        path
    }

    pub fn get_insert(&self, cmd: InsertCommand) -> &Shortcut {
        match cmd {
            InsertCommand::UseRobot => &self.ins_robot,
            InsertCommand::UseTurtle => &self.ins_turtle,
            InsertCommand::AlgBlock => &self.ins_alg,
            InsertCommand::WhileLoop => &self.ins_while,
            InsertCommand::RepeatLoop => &self.ins_repeat,
            InsertCommand::ForLoop => &self.ins_for,
            InsertCommand::IfBlock => &self.ins_if,
            InsertCommand::ChooseBlock => &self.ins_choose,
            InsertCommand::InputStmt => &self.ins_input,
            InsertCommand::OutputStmt => &self.ins_output,
        }
    }

    pub fn set_insert(&mut self, cmd: InsertCommand, sc: Shortcut) {
        match cmd {
            InsertCommand::UseRobot => self.ins_robot = sc,
            InsertCommand::UseTurtle => self.ins_turtle = sc,
            InsertCommand::AlgBlock => self.ins_alg = sc,
            InsertCommand::WhileLoop => self.ins_while = sc,
            InsertCommand::RepeatLoop => self.ins_repeat = sc,
            InsertCommand::ForLoop => self.ins_for = sc,
            InsertCommand::IfBlock => self.ins_if = sc,
            InsertCommand::ChooseBlock => self.ins_choose = sc,
            InsertCommand::InputStmt => self.ins_input = sc,
            InsertCommand::OutputStmt => self.ins_output = sc,
        }
    }

    pub fn effective_plugin_shortcut(
        &self,
        plugin_id: &str,
        binding_id: &str,
        default_shortcut: &str,
    ) -> Option<Shortcut> {
        let key = crate::plugins::PluginKeybindingRegistry::override_config_key(plugin_id, binding_id);
        if let Some(sc) = self.plugin_overrides.get(&key) {
            Some(sc.clone())
        } else {
            Shortcut::from_config_string(default_shortcut)
        }
    }

    pub fn set_plugin_override(&mut self, plugin_id: &str, binding_id: &str, sc: Shortcut) {
        let key = crate::plugins::PluginKeybindingRegistry::override_config_key(plugin_id, binding_id);
        self.plugin_overrides.insert(key, sc);
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        let mut cfg = Self::default();
        if let Ok(content) = fs::read_to_string(&path) {
            for line in content.lines() {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                if let Some((k, v)) = line.split_once('=') {
                    let k = k.trim();
                    let v = v.trim();
                    if let Some(sc) = Shortcut::from_config_string(v) {
                        match k {
                            "run" => cfg.run = sc,
                            "step" => cfg.step = sc,
                            "reset" => cfg.reset = sc,
                            "load" => cfg.load = sc,
                            "save" => cfg.save = sc,
                            other => {
                                if other.starts_with("plugin.") {
                                    cfg.plugin_overrides.insert(other.to_string(), sc);
                                } else {
                                    for &cmd in InsertCommand::all() {
                                        if other == cmd.config_key() {
                                            cfg.set_insert(cmd, sc.clone());
                                            break;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        cfg
    }

    pub fn save(&self) -> std::io::Result<()> {
        let path = Self::config_path();
        let mut content = format!(
            "# Настройки горячих клавиш NeoMir / Pole\n\
             run={}\n\
             step={}\n\
             reset={}\n\
             load={}\n\
             save={}\n",
            self.run.to_config_string(),
            self.step.to_config_string(),
            self.reset.to_config_string(),
            self.load.to_config_string(),
            self.save.to_config_string(),
        );
        for &cmd in InsertCommand::all() {
            content.push_str(&format!("{}={}\n", cmd.config_key(), self.get_insert(cmd).to_config_string()));
        }
        let mut override_keys: Vec<&String> = self.plugin_overrides.keys().collect();
        override_keys.sort();
        for k in override_keys {
            content.push_str(&format!("{}={}\n", k, self.plugin_overrides[k].to_config_string()));
        }
        fs::write(path, content)
    }
}

pub fn prompt_shortcut_recording<F>(
    parent: &impl IsA<gtk::Window>,
    action_title: &str,
    current: &Shortcut,
    is_en: bool,
    on_record: F,
) where
    F: Fn(Shortcut) + 'static,
{
    let dialog_title = if is_en { "Assign Shortcut" } else { "Назначение горячей клавиши" };
    let dialog = adw::Window::builder()
        .title(dialog_title)
        .modal(true)
        .transient_for(parent)
        .default_width(380)
        .default_height(220)
        .resizable(false)
        .build();

    let content_box = gtk::Box::new(gtk::Orientation::Vertical, 16);
    content_box.set_margin_start(24);
    content_box.set_margin_end(24);
    content_box.set_margin_top(24);
    content_box.set_margin_bottom(24);
    content_box.set_valign(gtk::Align::Center);

    let prompt_text = if is_en {
        format!("Press combination for:\n\"{}\"", action_title)
    } else {
        format!("Нажмите комбинацию для:\n«{}»", action_title)
    };
    let title_lbl = gtk::Label::builder()
        .label(&prompt_text)
        .justify(gtk::Justification::Center)
        .css_classes(["title-3"])
        .build();

    let waiting_text = if is_en {
        format!("Waiting for keypress... (current: {})", current.to_display_string())
    } else {
        format!("Ожидание нажатия... (текущая: {})", current.to_display_string())
    };
    let key_display = gtk::Label::builder()
        .label(&waiting_text)
        .justify(gtk::Justification::Center)
        .css_classes(["card", "title-2"])
        .margin_top(8)
        .margin_bottom(8)
        .build();

    let hint_text = if is_en {
        "Press keys on keyboard (e.g. Ctrl+4 or Shift+F10)\nPress Esc to cancel"
    } else {
        "Нажмите клавиши на клавиатуре (например, Ctrl+4 или Shift+F10)\nНажмите Esc для отмены"
    };
    let hint_lbl = gtk::Label::builder()
        .label(hint_text)
        .justify(gtk::Justification::Center)
        .css_classes(["dim-label", "caption"])
        .build();

    let cancel_label = if is_en { "Cancel" } else { "Отмена" };
    let btn_cancel = gtk::Button::builder()
        .label(cancel_label)
        .halign(gtk::Align::Center)
        .build();

    let dlg_cancel = dialog.clone();
    btn_cancel.connect_clicked(move |_| {
        dlg_cancel.close();
    });

    content_box.append(&title_lbl);
    content_box.append(&key_display);
    content_box.append(&hint_lbl);
    content_box.append(&btn_cancel);

    dialog.set_content(Some(&content_box));

    let dlg_close = dialog.clone();
    let on_record_rc = std::rc::Rc::new(on_record);
    let key_controller = gtk::EventControllerKey::new();

    key_controller.connect_key_pressed(move |_, keyval, _code, state| {
        if is_modifier_key(keyval) {
            let mut parts = Vec::new();
            if state.contains(gdk::ModifierType::CONTROL_MASK) || keyval == gdk::Key::Control_L || keyval == gdk::Key::Control_R {
                parts.push("Ctrl");
            }
            if state.contains(gdk::ModifierType::ALT_MASK) || keyval == gdk::Key::Alt_L || keyval == gdk::Key::Alt_R {
                parts.push("Alt");
            }
            if state.contains(gdk::ModifierType::SHIFT_MASK) || keyval == gdk::Key::Shift_L || keyval == gdk::Key::Shift_R {
                parts.push("Shift");
            }
            parts.push("...");
            key_display.set_text(&parts.join(" + "));
            return glib::Propagation::Stop;
        }

        let ctrl = state.contains(gdk::ModifierType::CONTROL_MASK);
        let shift = state.contains(gdk::ModifierType::SHIFT_MASK);
        let alt = state.contains(gdk::ModifierType::ALT_MASK);

        // If user presses Escape without modifiers, cancel
        if keyval == gdk::Key::Escape && !ctrl && !shift && !alt {
            dlg_close.close();
            return glib::Propagation::Stop;
        }

        let new_shortcut = Shortcut::new(keyval, ctrl, shift, alt);
        on_record_rc(new_shortcut);
        dlg_close.close();
        glib::Propagation::Stop
    });

    dialog.add_controller(key_controller);
    dialog.present();
}
