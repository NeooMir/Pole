use gtk::{prelude::*, glib};
use std::rc::Rc;
use std::cell::RefCell;
use crate::lang::vm::VirtualMachine;

pub struct DebugView {
    pub container: gtk::Box,
    pub var_list: gtk::ListBox,
    pub instr_list: gtk::ListBox,
}

impl DebugView {
    pub fn new(vm: Rc<RefCell<Option<VirtualMachine>>>) -> Self {
        let container = gtk::Box::new(gtk::Orientation::Vertical, 6);
        container.set_margin_start(10);
        container.set_margin_end(10);
        container.set_margin_top(10);

        let label = gtk::Label::new(Some("Debugger (IDA-style)"));
        container.append(&label);

        // Variables Watch
        let var_list = gtk::ListBox::new();
        var_list.add_css_class("boxed-list");
        container.append(&gtk::Label::new(Some("Variables")));
        container.append(&var_list);

        // Disassembler
        let instr_list = gtk::ListBox::new();
        instr_list.add_css_class("boxed-list");
        container.append(&gtk::Label::new(Some("Disassembler")));
        container.append(&instr_list);

        Self { container, var_list, instr_list }
    }

    pub fn refresh(&self, vm: &VirtualMachine) {
        // Clear existing
        while let Some(child) = self.var_list.first_child() {
            self.var_list.remove(&child);
        }
        while let Some(child) = self.instr_list.first_child() {
            self.instr_list.remove(&child);
        }

        // Populate vars
        for (name, val) in vm.get_debug_state() {
            let row = gtk::Label::new(Some(&format!("{}: {}", name, val)));
            row.set_halign(gtk::Align::Start);
            self.var_list.append(&row);
        }

        // Populate instructions
        for (idx, instr) in vm.instructions.iter().enumerate() {
            let text = format!("{:?}", instr);
            let row = gtk::Label::new(Some(&text));
            row.set_halign(gtk::Align::Start);
            if idx == vm.pc {
                row.add_css_class("selection-mode"); // Use system highlight
            }
            self.instr_list.append(&row);
        }
    }
}
