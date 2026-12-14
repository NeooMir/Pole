use crate::lang::ast::*;
use crate::robot::{Direction, RobotField};
use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_CALL_DEPTH: usize = 500;
const MAX_STEP_OPS: usize = 100_000;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Int(i64),
    Float(f64),
    Bool(bool),
    Char(char),
    String(String),
    Array {
        elem_type: VarType,
        bounds: Vec<(i64, i64)>,
        data: Vec<Value>,
    },
}

impl std::fmt::Display for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Value::Int(i) => write!(f, "{}", i),
            Value::Float(fl) => {
                if *fl == 0.0 {
                    write!(f, "0")
                } else {
                    write!(f, "{}", fl)
                }
            }
            Value::Bool(b) => write!(f, "{}", if *b { "да" } else { "нет" }),
            Value::Char(c) => write!(f, "{}", c),
            Value::String(s) => write!(f, "{}", s),
            Value::Array { data, .. } => {
                write!(f, "[")?;
                for (idx, item) in data.iter().enumerate() {
                    if idx > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{}", item)?;
                }
                write!(f, "]")
            }
        }
    }
}

#[derive(Debug, Clone)]
pub enum Instruction {
    Line(usize),
    RobotCmd(RobotAction, usize),
    VarDecl {
        items: Vec<(String, Option<Expr>)>,
        var_type: VarType,
        is_global: bool,
        line: usize,
    },
    ArrayDecl {
        elem_type: VarType,
        decls: Vec<(String, Vec<(Expr, Expr)>)>,
        is_global: bool,
        line: usize,
    },
    Assign(String, Expr, usize),
    AssignIndex {
        var: String,
        indices: Vec<Expr>,
        expr: Expr,
        line: usize,
    },
    Assert(Expr, usize),
    Input(Vec<Expr>, usize),
    Print(Vec<PrintItem>, usize),
    Jump(usize),
    JumpIfFalse(Expr, usize),
    JumpIfTrue(Expr, usize),
    ForInit {
        loop_id: usize,
        var: String,
        from: Expr,
        to: Expr,
        step: Option<Expr>,
        jump_if_empty: usize,
    },
    ForNext {
        loop_id: usize,
        var: String,
        loop_top: usize,
    },
    RepeatInit {
        counter_idx: usize,
        times: Expr,
        jump_if_zero: usize,
    },
    RepeatNext {
        counter_idx: usize,
        loop_top: usize,
    },
    Call {
        name: String,
        args: Vec<Expr>,
        line: usize,
    },
    Return,
    Halt,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StepResult {
    Stepped { line: usize },
    RobotMoved { line: usize },
    Output(String),
    NeedInput { vars: Vec<String>, line: usize },
    Finished,
    Error { line: usize, message: String },
}

#[derive(Debug, Clone)]
struct CompiledSub {
    name: String,
    start_pc: usize,
    params: Vec<ParamDecl>,
    return_type: Option<VarType>,
    preconditions: Vec<(Expr, usize)>,
    postconditions: Vec<(Expr, usize)>,
}

#[derive(Debug, Clone)]
struct CallFrame {
    return_pc: usize,
    locals: HashMap<String, Value>,
    var_types: HashMap<String, VarType>,
    repeat_counters: HashMap<usize, i64>,
    for_bounds: HashMap<usize, (i64, i64)>,
    out_bindings: Vec<(String, String)>, // (callee_key, caller_key)
    postconditions: Vec<(Expr, usize)>,
    return_type: Option<VarType>,
}

impl CallFrame {
    fn new_root() -> Self {
        Self {
            return_pc: 0,
            locals: HashMap::new(),
            var_types: HashMap::new(),
            repeat_counters: HashMap::new(),
            for_bounds: HashMap::new(),
            out_bindings: Vec::new(),
            postconditions: Vec::new(),
            return_type: None,
        }
    }
}

pub struct VirtualMachine {
    pub instructions: Vec<Instruction>,
    pub pc: usize,
    pub current_line: usize,
    pub variables: HashMap<String, Value>, // mirrors globals + active locals for inspection/backwards compat
    globals: HashMap<String, Value>,
    global_types: HashMap<String, VarType>,
    frames: Vec<CallFrame>,
    subroutines: HashMap<String, CompiledSub>,
    last_return_value: Option<Value>,
    input_buffer: String,
    rng_state: u64,
    pub halted: bool,
    pub marginalia: HashMap<usize, String>,
}

impl VirtualMachine {
    pub fn compile(program: &Program) -> Result<Self, String> {
        let mut compiler = Compiler::new();
        compiler.compile_program(program)?;

        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9_7F4A_7C15)
            | 1;

        let mut initial_frame = CallFrame::new_root();
        if let Some(ref main_alg) = program.main_alg {
            initial_frame.return_type = main_alg.return_type.clone();
            initial_frame.postconditions = main_alg.postconditions.clone();
            if let Some(ref rt) = main_alg.return_type {
                initial_frame
                    .locals
                    .insert("знач".to_string(), Value::default_for(rt));
                initial_frame
                    .var_types
                    .insert("знач".to_string(), rt.clone());
            }
        }

        Ok(Self {
            instructions: compiler.instructions,
            pc: 0,
            current_line: 1,
            variables: HashMap::new(),
            globals: HashMap::new(),
            global_types: HashMap::new(),
            frames: vec![initial_frame],
            subroutines: compiler.subroutines,
            last_return_value: None,
            input_buffer: String::new(),
            rng_state: seed,
            halted: false,
            marginalia: HashMap::new(),
        })
    }

    pub fn reset(&mut self) {
        self.pc = 0;
        self.current_line = 1;
        self.variables.clear();
        self.globals.clear();
        self.global_types.clear();
        self.frames = vec![CallFrame::new_root()];
        self.last_return_value = None;
        self.input_buffer.clear();
        self.halted = false;
        self.marginalia.clear();
    }

    pub fn feed_input(&mut self, text: &str) {
        self.input_buffer.push_str(text);
        if !text.ends_with('\n') {
            self.input_buffer.push('\n');
        }
    }

    pub fn marginalia(&self) -> &HashMap<usize, String> {
        &self.marginalia
    }

    /// Returns a snapshot of all currently accessible variables for debug inspection.
    pub fn get_debug_state(&self) -> HashMap<String, Value> {
        let mut state = self.globals.clone();
        if let Some(frame) = self.frames.last() {
            state.extend(frame.locals.clone());
        }
        state
    }

    /// Returns a snapshot of types for all currently accessible variables.
    pub fn get_debug_types(&self) -> HashMap<String, VarType> {
        let mut types = self.global_types.clone();
        if let Some(frame) = self.frames.last() {
            types.extend(frame.var_types.clone());
        }
        types
    }

    fn key(name: &str) -> String {
        name.to_lowercase()
    }

    fn get_var(&self, name: &str) -> Option<Value> {
        let k = Self::key(name);
        if let Some(frame) = self.frames.last() {
            if let Some(v) = frame.locals.get(&k) {
                return Some(v.clone());
            }
        }
        self.globals.get(&k).cloned()
    }

    fn get_var_type(&self, name: &str) -> Option<VarType> {
        let k = Self::key(name);
        if let Some(frame) = self.frames.last() {
            if let Some(vt) = frame.var_types.get(&k) {
                return Some(vt.clone());
            }
        }
        self.global_types.get(&k).cloned()
    }

    fn set_var(&mut self, name: &str, val: Value) {
        let k = Self::key(name);
        self.variables.insert(k.clone(), val.clone());
        if let Some(frame) = self.frames.last_mut() {
            if frame.locals.contains_key(&k) || !self.globals.contains_key(&k) {
                frame.locals.insert(k, val);
                return;
            }
        }
        self.globals.insert(k, val);
    }

    fn coerce_for_type(val: Value, vt: &VarType) -> Result<Value, String> {
        match (vt, val) {
            (VarType::Cel, Value::Int(i)) => Ok(Value::Int(i)),
            (VarType::Veshch, Value::Float(f)) => Ok(Value::Float(f)),
            (VarType::Veshch, Value::Int(i)) => Ok(Value::Float(i as f64)),
            (VarType::Log, Value::Bool(b)) => Ok(Value::Bool(b)),
            (VarType::Sim, Value::Char(c)) => Ok(Value::Char(c)),
            (VarType::Sim, Value::String(s)) if s.chars().count() == 1 => {
                Ok(Value::Char(s.chars().next().unwrap()))
            }
            (VarType::Lit, Value::String(s)) => Ok(Value::String(s)),
            (VarType::Lit, Value::Char(c)) => Ok(Value::String(c.to_string())),
            (expected, got) => Err(format!(
                "Несовместимый тип значения {} для типа {:?}",
                got, expected
            )),
        }
    }

    pub fn step(&mut self, robot: &mut RobotField) -> StepResult {
        if self.halted {
            return StepResult::Finished;
        }

        let mut ops_count = 0usize;
        let start_line = self.current_line;

        loop {
            ops_count += 1;
            if ops_count > MAX_STEP_OPS {
                self.halted = true;
                return StepResult::Error {
                    line: self.current_line,
                    message: "Превышен лимит инструкций (возможно, зацикливание)".to_string(),
                };
            }

            if self.pc >= self.instructions.len() {
                self.halted = true;
                return StepResult::Finished;
            }

            match self.exec_one_instruction(robot, &mut ops_count) {
                Ok(Some(res)) => return res,
                Ok(None) => {
                    if self.current_line != start_line && ops_count > 1 && !self.halted {
                        return StepResult::Stepped {
                            line: self.current_line,
                        };
                    }
                }
                Err(message) => {
                    self.halted = true;
                    return StepResult::Error {
                        line: self.current_line,
                        message,
                    };
                }
            }
        }
    }

    fn exec_one_instruction(
        &mut self,
        robot: &mut RobotField,
        ops_count: &mut usize,
    ) -> Result<Option<StepResult>, String> {
        let instr = self.instructions[self.pc].clone();
        match instr {
            Instruction::Line(l) => {
                self.current_line = l;
                self.pc += 1;
                Ok(None)
            }
            Instruction::RobotCmd(action, line) => {
                self.current_line = line;
                self.pc += 1;
                let action_name = match action {
                    RobotAction::Vlevo => "влево",
                    RobotAction::Vpravo => "вправо",
                    RobotAction::Vverh => "вверх",
                    RobotAction::Vniz => "вниз",
                    RobotAction::Zakrasit => "закрасить",
                };
                self.marginalia.insert(line, action_name.to_string());
                match action {
                    RobotAction::Vlevo => robot.move_robot(&Direction::Left)?,
                    RobotAction::Vpravo => robot.move_robot(&Direction::Right)?,
                    RobotAction::Vverh => robot.move_robot(&Direction::Up)?,
                    RobotAction::Vniz => robot.move_robot(&Direction::Down)?,
                    RobotAction::Zakrasit => robot.paint_cell(),
                }
                Ok(Some(StepResult::RobotMoved { line }))
            }
            Instruction::VarDecl {
                items,
                var_type,
                is_global,
                line,
            } => {
                self.current_line = line;
                self.pc += 1;
                let mut summary = Vec::new();
                for (name, init_expr) in items {
                    let k = Self::key(&name);
                    let val = if let Some(expr) = init_expr {
                        let raw = self.eval_expr(&expr, robot, ops_count)?;
                        Self::coerce_for_type(raw, &var_type)?
                    } else {
                        Value::default_for(&var_type)
                    };
                    if is_global {
                        self.globals.insert(k.clone(), val.clone());
                        self.global_types.insert(k.clone(), var_type.clone());
                    } else if let Some(frame) = self.frames.last_mut() {
                        frame.locals.insert(k.clone(), val.clone());
                        frame.var_types.insert(k.clone(), var_type.clone());
                    }
                    self.variables.insert(k, val.clone());
                    summary.push(format!("{} = {}", name, val));
                }
                if !summary.is_empty() {
                    self.marginalia.insert(line, summary.join(", "));
                }
                Ok(None)
            }
            Instruction::ArrayDecl {
                elem_type,
                decls,
                is_global,
                line,
            } => {
                self.current_line = line;
                self.pc += 1;
                for (name, bound_exprs) in decls {
                    let mut bounds = Vec::with_capacity(bound_exprs.len());
                    let mut total_len: usize = 1;
                    for (lo_e, hi_e) in bound_exprs {
                        let lo = self.eval_expr(&lo_e, robot, ops_count)?.as_int()?;
                        let hi = self.eval_expr(&hi_e, robot, ops_count)?.as_int()?;
                        if hi < lo {
                            return Err(format!(
                                "Некорректные границы массива '{}': {}:{}",
                                name, lo, hi
                            ));
                        }
                        let dim = (hi - lo + 1) as usize;
                        total_len = total_len
                            .checked_mul(dim)
                            .filter(|&n| n <= 1_000_000)
                            .ok_or_else(|| format!("Слишком большой размер массива '{}'", name))?;
                        bounds.push((lo, hi));
                    }
                    let arr = Value::Array {
                        elem_type: elem_type.clone(),
                        bounds,
                        data: vec![Value::default_for(&elem_type); total_len],
                    };
                    let k = Self::key(&name);
                    if is_global {
                        self.globals.insert(k.clone(), arr.clone());
                    } else if let Some(frame) = self.frames.last_mut() {
                        frame.locals.insert(k.clone(), arr.clone());
                    }
                    self.variables.insert(k, arr);
                }
                Ok(None)
            }
            Instruction::Assign(var, expr, line) => {
                self.current_line = line;
                self.pc += 1;
                let raw = self.eval_expr(&expr, robot, ops_count)?;
                let val = if let Some(vt) = self.get_var_type(&var) {
                    Self::coerce_for_type(raw, &vt)?
                } else {
                    raw
                };
                self.marginalia.insert(line, format!("{} = {}", var, val));
                self.set_var(&var, val);
                Ok(None)
            }
            Instruction::AssignIndex {
                var,
                indices,
                expr,
                line,
            } => {
                self.current_line = line;
                self.pc += 1;
                let rhs = self.eval_expr(&expr, robot, ops_count)?;
                let mut idx_vals = Vec::with_capacity(indices.len());
                for idx_e in indices {
                    idx_vals.push(self.eval_expr(&idx_e, robot, ops_count)?.as_int()?);
                }

                let mut container = self
                    .get_var(&var)
                    .ok_or_else(|| format!("Неопределенная переменная '{}'", var))?;
                match &mut container {
                    Value::Array {
                        elem_type,
                        bounds,
                        data,
                    } => {
                        let flat = compute_flat_index(&var, bounds, &idx_vals)?;
                        let coerced = Self::coerce_for_type(rhs.clone(), elem_type)?;
                        data[flat] = coerced;
                        self.marginalia.insert(line, format!("{}[...] = {}", var, rhs));
                    }
                    Value::String(s) => {
                        if idx_vals.len() != 1 {
                            return Err("Для строки допускается только один индекс".to_string());
                        }
                        let pos = idx_vals[0];
                        let mut chars: Vec<char> = s.chars().collect();
                        if pos < 1 || (pos as usize) > chars.len() {
                            return Err(format!(
                                "Индекс символа {} вне границ строки '{}' (длина {})",
                                pos,
                                var,
                                chars.len()
                            ));
                        }
                        let ch = match rhs {
                            Value::Char(c) => c,
                            Value::String(ref st) if st.chars().count() == 1 => {
                                st.chars().next().unwrap()
                            }
                            _ => {
                                return Err(
                                    "В позицию строки можно присвоить только символ".to_string()
                                )
                            }
                        };
                        chars[(pos - 1) as usize] = ch;
                        *s = chars.into_iter().collect();
                        self.marginalia
                            .insert(line, format!("{}[{}] = '{}'", var, pos, ch));
                    }
                    _ => return Err(format!("Переменная '{}' не является таблицей или строкой", var)),
                }
                self.set_var(&var, container);
                Ok(None)
            }
            Instruction::Assert(cond, line) => {
                self.current_line = line;
                self.pc += 1;
                let val = self.eval_expr(&cond, robot, ops_count)?;
                if !val.is_truthy() {
                    return Err(format!("Утверждение не выполнено (утв) на строке {}", line));
                }
                self.marginalia.insert(line, "утв: да".to_string());
                Ok(None)
            }
            Instruction::Input(targets, line) => {
                self.current_line = line;
                let saved_buf = self.input_buffer.clone();
                let mut var_names = Vec::new();
                for t in &targets {
                    if let Expr::Var(n) = t {
                        var_names.push(n.clone());
                    } else if let Expr::Index { target, .. } = t {
                        if let Expr::Var(n) = target.as_ref() {
                            var_names.push(format!("{}[...]", n));
                        }
                    }
                }

                let target_count = targets.len();
                let mut assignments: Vec<(Expr, Value)> = Vec::with_capacity(target_count);
                for (idx, target) in targets.iter().enumerate() {
                    let expected_type = match target {
                        Expr::Var(n) => self.get_var_type(n),
                        Expr::Index { target: inner, .. } => {
                            if let Expr::Var(n) = inner.as_ref() {
                                match self.get_var(n) {
                                    Some(Value::Array { elem_type, .. }) => Some(elem_type),
                                    Some(Value::String(_)) => Some(VarType::Sim),
                                    _ => None,
                                }
                            } else {
                                None
                            }
                        }
                        _ => None,
                    };

                    let parsed = match self.try_consume_input(expected_type.as_ref(), idx + 1 == target_count) {
                        Ok(Some(v)) => v,
                        Ok(None) => {
                            // Restore input buffer atomically and wait for user input
                            self.input_buffer = saved_buf;
                            return Ok(Some(StepResult::NeedInput {
                                vars: var_names,
                                line,
                            }));
                        }
                        Err(e) => {
                            self.input_buffer = saved_buf;
                            return Err(e);
                        }
                    };
                    assignments.push((target.clone(), parsed));
                }

                self.pc += 1;
                let mut marg_parts = Vec::new();
                for (target, val) in assignments {
                    match target {
                        Expr::Var(name) => {
                            marg_parts.push(format!("{} = {}", name, val));
                            self.set_var(&name, val);
                        }
                        Expr::Index { target: inner, indices } => {
                            if let Expr::Var(name) = *inner {
                                let mut idx_vals = Vec::with_capacity(indices.len());
                                for idx_e in indices {
                                    idx_vals.push(self.eval_expr(&idx_e, robot, ops_count)?.as_int()?);
                                }
                                let mut container = self
                                    .get_var(&name)
                                    .ok_or_else(|| format!("Неопределенная переменная '{}'", name))?;
                                match &mut container {
                                    Value::Array { elem_type, bounds, data } => {
                                        let flat = compute_flat_index(&name, bounds, &idx_vals)?;
                                        let coerced = Self::coerce_for_type(val.clone(), elem_type)?;
                                        data[flat] = coerced;
                                    }
                                    _ => return Err(format!("'{}' не является таблицей", name)),
                                }
                                marg_parts.push(format!("{}[...] = {}", name, val));
                                self.set_var(&name, container);
                            }
                        }
                        _ => {}
                    }
                }
                if !marg_parts.is_empty() {
                    self.marginalia.insert(line, format!("ввод: {}", marg_parts.join(", ")));
                }
                Ok(None)
            }
            Instruction::Print(items, line) => {
                self.current_line = line;
                self.pc += 1;
                let mut out = String::new();
                for item in items {
                    match item {
                        PrintItem::Newline => out.push('\n'),
                        PrintItem::Expr {
                            expr,
                            width,
                            precision,
                        } => {
                            let val = self.eval_expr(&expr, robot, ops_count)?;
                            let w = match width {
                                Some(w_e) => Some(self.eval_expr(&w_e, robot, ops_count)?.as_int()?.max(0) as usize),
                                None => None,
                            };
                            let p = match precision {
                                Some(p_e) => Some(self.eval_expr(&p_e, robot, ops_count)?.as_int()?.max(0) as usize),
                                None => None,
                            };
                            out.push_str(&format_print_value(&val, w, p));
                        }
                    }
                }
                let trimmed = out.trim();
                if !trimmed.is_empty() {
                    self.marginalia.insert(line, format!("вывод: {}", trimmed));
                }
                Ok(Some(StepResult::Output(out)))
            }
            Instruction::Jump(target) => {
                self.pc = target;
                Ok(None)
            }
            Instruction::JumpIfFalse(cond, target) => {
                let val = self.eval_expr(&cond, robot, ops_count)?;
                let is_true = val.is_truthy();
                self.marginalia
                    .insert(self.current_line, (if is_true { "да" } else { "нет" }).to_string());
                if !is_true {
                    self.pc = target;
                } else {
                    self.pc += 1;
                }
                Ok(None)
            }
            Instruction::JumpIfTrue(cond, target) => {
                let val = self.eval_expr(&cond, robot, ops_count)?;
                let is_true = val.is_truthy();
                self.marginalia
                    .insert(self.current_line, (if is_true { "да" } else { "нет" }).to_string());
                if is_true {
                    self.pc = target;
                } else {
                    self.pc += 1;
                }
                Ok(None)
            }
            Instruction::ForInit {
                loop_id,
                var,
                from,
                to,
                step,
                jump_if_empty,
            } => {
                self.pc += 1;
                let from_val = self.eval_expr(&from, robot, ops_count)?.as_int()?;
                let to_val = self.eval_expr(&to, robot, ops_count)?.as_int()?;
                let step_val = if let Some(s) = step {
                    self.eval_expr(&s, robot, ops_count)?.as_int()?
                } else {
                    1
                };
                if step_val == 0 {
                    return Err("Шаг цикла 'для' не может быть равен 0".to_string());
                }

                self.marginalia
                    .insert(self.current_line, format!("{} = {}", var, from_val));
                self.set_var(&var, Value::Int(from_val));
                if let Some(frame) = self.frames.last_mut() {
                    frame.for_bounds.insert(loop_id, (to_val, step_val));
                }
                if (step_val > 0 && from_val > to_val) || (step_val < 0 && from_val < to_val) {
                    self.pc = jump_if_empty;
                }
                Ok(None)
            }
            Instruction::ForNext {
                loop_id,
                var,
                loop_top,
            } => {
                let (to_val, step_val) = self
                    .frames
                    .last()
                    .and_then(|f| f.for_bounds.get(&loop_id).copied())
                    .unwrap_or((0, 1));
                let curr = self.get_var(&var).and_then(|v| v.as_int().ok()).unwrap_or(0);
                let next = curr
                    .checked_add(step_val)
                    .ok_or_else(|| "Переполнение переменной цикла 'для'".to_string())?;
                self.set_var(&var, Value::Int(next));
                self.marginalia
                    .insert(self.current_line, format!("{} = {}", var, next));

                if (step_val > 0 && next <= to_val) || (step_val < 0 && next >= to_val) {
                    self.pc = loop_top;
                } else {
                    self.pc += 1;
                }
                Ok(None)
            }
            Instruction::RepeatInit {
                counter_idx,
                times,
                jump_if_zero,
            } => {
                self.pc += 1;
                let count = self.eval_expr(&times, robot, ops_count)?.as_int()?;
                self.marginalia
                    .insert(self.current_line, format!("раз: {}", count));
                if let Some(frame) = self.frames.last_mut() {
                    frame.repeat_counters.insert(counter_idx, count);
                }
                if count <= 0 {
                    self.pc = jump_if_zero;
                }
                Ok(None)
            }
            Instruction::RepeatNext {
                counter_idx,
                loop_top,
            } => {
                let rem = if let Some(frame) = self.frames.last_mut() {
                    if let Some(c) = frame.repeat_counters.get_mut(&counter_idx) {
                        *c -= 1;
                        *c
                    } else {
                        0
                    }
                } else {
                    0
                };
                if rem > 0 {
                    self.marginalia
                        .insert(self.current_line, format!("шаг {}", rem));
                    self.pc = loop_top;
                } else {
                    self.pc += 1;
                }
                Ok(None)
            }
            Instruction::Call { name, args, line } => {
                self.current_line = line;
                self.pc += 1;
                let lower = Self::key(&name);
                if self.try_exec_builtin_proc(&lower, &args, robot, ops_count)? {
                    return Ok(None);
                }
                self.enter_subroutine(&lower, &args, self.pc, robot, ops_count)?;
                Ok(None)
            }
            Instruction::Return => {
                // Check postconditions ('надо') in active frame before popping
                let postconds = self
                    .frames
                    .last()
                    .map(|f| f.postconditions.clone())
                    .unwrap_or_default();
                for (cond, cond_line) in postconds {
                    let ok = self.eval_expr(&cond, robot, ops_count)?.is_truthy();
                    if !ok {
                        return Err(format!(
                            "Не выполнено условие 'надо' на строке {}",
                            cond_line
                        ));
                    }
                }

                if self.frames.len() <= 1 {
                    self.halted = true;
                    return Ok(Some(StepResult::Finished));
                }

                let finished = self.frames.pop().unwrap();
                self.last_return_value = finished.locals.get("знач").cloned();
                // Copy back рез / аргрез parameters to caller frame (or globals)
                for (callee_k, caller_k) in finished.out_bindings {
                    if let Some(val) = finished.locals.get(&callee_k) {
                        self.set_var(&caller_k, val.clone());
                    }
                }
                self.pc = finished.return_pc;
                Ok(None)
            }
            Instruction::Halt => {
                // Check postconditions on main algorithm if present
                let postconds = self
                    .frames
                    .last()
                    .map(|f| f.postconditions.clone())
                    .unwrap_or_default();
                for (cond, cond_line) in postconds {
                    let ok = self.eval_expr(&cond, robot, ops_count)?.is_truthy();
                    if !ok {
                        return Err(format!(
                            "Не выполнено условие 'надо' на строке {}",
                            cond_line
                        ));
                    }
                }
                self.halted = true;
                Ok(Some(StepResult::Finished))
            }
        }
    }

    fn try_consume_input(
        &mut self,
        expected: Option<&VarType>,
        last_in_stmt: bool,
    ) -> Result<Option<Value>, String> {
        if matches!(expected, Some(VarType::Lit)) && last_in_stmt {
            // Read whole line (if any newline or non-empty buffered text)
            let trimmed_all = self.input_buffer.trim_start_matches(['\r', '\n']);
            if trimmed_all.is_empty() {
                return Ok(None);
            }
            let (line_val, rest) = if let Some(pos) = trimmed_all.find('\n') {
                (
                    trimmed_all[..pos].trim_end_matches('\r').to_string(),
                    trimmed_all[pos + 1..].to_string(),
                )
            } else {
                (trimmed_all.trim_end_matches('\r').to_string(), String::new())
            };
            self.input_buffer = rest;
            return Ok(Some(Value::String(line_val)));
        }

        // Token-based read for numbers, booleans, chars, or multi-var inputs
        let trimmed = self.input_buffer.trim_start();
        if trimmed.is_empty() {
            return Ok(None);
        }

        if matches!(expected, Some(VarType::Sim)) {
            let mut chars = trimmed.chars();
            let c = chars.next().unwrap();
            self.input_buffer = chars.as_str().to_string();
            return Ok(Some(Value::Char(c)));
        }

        let end = trimmed
            .find(char::is_whitespace)
            .unwrap_or(trimmed.len());
        let token = trimmed[..end].to_string();
        self.input_buffer = trimmed[end..].to_string();

        match expected {
            Some(VarType::Cel) => {
                let n = token
                    .parse::<i64>()
                    .map_err(|_| format!("Ошибка ввода: '{}' не является целым числом", token))?;
                Ok(Some(Value::Int(n)))
            }
            Some(VarType::Veshch) => {
                let f = token
                    .replace(',', ".")
                    .parse::<f64>()
                    .map_err(|_| format!("Ошибка ввода: '{}' не является вещественным числом", token))?;
                Ok(Some(Value::Float(f)))
            }
            Some(VarType::Log) => match token.to_lowercase().as_str() {
                "да" | "true" | "1" => Ok(Some(Value::Bool(true))),
                "нет" | "false" | "0" => Ok(Some(Value::Bool(false))),
                _ => Err(format!("Ошибка ввода: '{}' не является логическим значением (да/нет)", token)),
            },
            Some(VarType::Lit) => Ok(Some(Value::String(token))),
            Some(VarType::Sim) => unreachable!(),
            None => {
                if let Ok(n) = token.parse::<i64>() {
                    Ok(Some(Value::Int(n)))
                } else if let Ok(f) = token.parse::<f64>() {
                    Ok(Some(Value::Float(f)))
                } else {
                    match token.to_lowercase().as_str() {
                        "да" | "true" => Ok(Some(Value::Bool(true))),
                        "нет" | "false" => Ok(Some(Value::Bool(false))),
                        _ => Ok(Some(Value::String(token))),
                    }
                }
            }
        }
    }

    fn enter_subroutine(
        &mut self,
        lower_name: &str,
        args: &[Expr],
        return_pc: usize,
        robot: &mut RobotField,
        ops_count: &mut usize,
    ) -> Result<(), String> {
        if self.frames.len() >= MAX_CALL_DEPTH {
            return Err("Превышена максимальная глубина рекурсии".to_string());
        }
        let sub = self
            .subroutines
            .get(lower_name)
            .cloned()
            .ok_or_else(|| format!("Неизвестный алгоритм '{}'", lower_name))?;

        if args.len() != sub.params.len() {
            return Err(format!(
                "Алгоритм '{}' ожидает {} аргументов, передано {}",
                sub.name,
                sub.params.len(),
                args.len()
            ));
        }

        let mut new_frame = CallFrame {
            return_pc,
            locals: HashMap::new(),
            var_types: HashMap::new(),
            repeat_counters: HashMap::new(),
            for_bounds: HashMap::new(),
            out_bindings: Vec::new(),
            postconditions: sub.postconditions.clone(),
            return_type: sub.return_type.clone(),
        };

        if let Some(ref rt) = sub.return_type {
            new_frame
                .locals
                .insert("знач".to_string(), Value::default_for(rt));
            new_frame.var_types.insert("знач".to_string(), rt.clone());
        }

        for (param, arg_expr) in sub.params.iter().zip(args.iter()) {
            let param_k = Self::key(&param.name);
            new_frame
                .var_types
                .insert(param_k.clone(), param.var_type.clone());

            match param.mode {
                ParamMode::Arg => {
                    let val = self.eval_expr(arg_expr, robot, ops_count)?;
                    let coerced = if param.is_array {
                        val
                    } else {
                        Self::coerce_for_type(val, &param.var_type)?
                    };
                    new_frame.locals.insert(param_k, coerced);
                }
                ParamMode::Rez => {
                    let caller_var = match arg_expr {
                        Expr::Var(v) => Self::key(v),
                        _ => {
                            return Err(format!(
                                "Для параметра 'рез {}' должна передаваться переменная",
                                param.name
                            ))
                        }
                    };
                    new_frame
                        .locals
                        .insert(param_k.clone(), Value::default_for(&param.var_type));
                    new_frame.out_bindings.push((param_k, caller_var));
                }
                ParamMode::ArgRez => {
                    let caller_var = match arg_expr {
                        Expr::Var(v) => Self::key(v),
                        _ => {
                            return Err(format!(
                                "Для параметра 'аргрез {}' должна передаваться переменная",
                                param.name
                            ))
                        }
                    };
                    let val = self.eval_expr(arg_expr, robot, ops_count)?;
                    let coerced = if param.is_array {
                        val
                    } else {
                        Self::coerce_for_type(val, &param.var_type)?
                    };
                    new_frame.locals.insert(param_k.clone(), coerced);
                    new_frame.out_bindings.push((param_k, caller_var));
                }
            }
        }

        self.frames.push(new_frame);

        // Check preconditions ('дано')
        for (pre_expr, pre_line) in &sub.preconditions {
            let ok = self.eval_expr(pre_expr, robot, ops_count)?.is_truthy();
            if !ok {
                return Err(format!(
                    "Не выполнено условие 'дано' алгоритма '{}' на строке {}",
                    sub.name, pre_line
                ));
            }
        }

        self.pc = sub.start_pc;
        Ok(())
    }

    fn eval_user_fn_call(
        &mut self,
        lower_name: &str,
        args: &[Expr],
        robot: &mut RobotField,
        ops_count: &mut usize,
    ) -> Result<Value, String> {
        let target_depth = self.frames.len();
        let saved_pc = self.pc;
        let saved_line = self.current_line;
        self.last_return_value = None;

        self.enter_subroutine(lower_name, args, saved_pc, robot, ops_count)?;

        while self.frames.len() > target_depth {
            *ops_count += 1;
            if *ops_count > MAX_STEP_OPS {
                return Err("Превышен лимит инструкций при вызове функции".to_string());
            }
            if self.pc >= self.instructions.len() {
                return Err("Неожиданный конец программы при выполнении функции".to_string());
            }
            match self.exec_one_instruction(robot, ops_count)? {
                Some(StepResult::NeedInput { .. }) => {
                    return Err("Команда 'ввод' внутри выражения функции не поддерживается".to_string())
                }
                Some(StepResult::Finished) => break,
                _ => {}
            }
        }

        self.pc = saved_pc;
        self.current_line = saved_line;

        self.last_return_value.take().ok_or_else(|| {
            format!(
                "Функция '{}' завершилась без возвращаемого значения ('знач')",
                lower_name
            )
        })
    }

    fn next_rand_u64(&mut self) -> u64 {
        let mut x = self.rng_state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng_state = x;
        x
    }

    fn eval_expr(
        &mut self,
        expr: &Expr,
        robot: &mut RobotField,
        ops_count: &mut usize,
    ) -> Result<Value, String> {
        match expr {
            Expr::Int(i) => Ok(Value::Int(*i)),
            Expr::Float(f) => Ok(Value::Float(*f)),
            Expr::Bool(b) => Ok(Value::Bool(*b)),
            Expr::Char(c) => Ok(Value::Char(*c)),
            Expr::String(s) => Ok(Value::String(s.clone())),
            Expr::Var(name) => {
                if let Some(val) = self.get_var(name) {
                    Ok(val)
                } else {
                    let k = Self::key(name);
                    if self.subroutines.contains_key(&k) {
                        self.eval_user_fn_call(&k, &[], robot, ops_count)
                    } else {
                        Err(format!("Неопределенная переменная '{}'", name))
                    }
                }
            }
            Expr::RobotWallCheck { dir, expect_wall } => {
                let wall = robot.has_wall(dir);
                Ok(Value::Bool(wall == *expect_wall))
            }
            Expr::RobotPaintedCheck { expect_painted } => {
                let painted = robot.is_painted();
                Ok(Value::Bool(painted == *expect_painted))
            }
            Expr::RobotTemperature => Ok(Value::Float(robot.get_temperature())),
            Expr::RobotRadiation => Ok(Value::Float(robot.get_radiation())),
            Expr::Index { target, indices } => {
                let base = self.eval_expr(target, robot, ops_count)?;
                let mut idx_vals = Vec::with_capacity(indices.len());
                for idx_e in indices {
                    idx_vals.push(self.eval_expr(idx_e, robot, ops_count)?.as_int()?);
                }
                match base {
                    Value::Array { bounds, data, .. } => {
                        let flat = compute_flat_index("массив", &bounds, &idx_vals)?;
                        Ok(data[flat].clone())
                    }
                    Value::String(s) => {
                        if idx_vals.len() != 1 {
                            return Err("Для индексации строки требуется 1 индекс".to_string());
                        }
                        let pos = idx_vals[0];
                        let chars: Vec<char> = s.chars().collect();
                        if pos < 1 || (pos as usize) > chars.len() {
                            return Err(format!(
                                "Индекс {} вне границ строки длиной {}",
                                pos,
                                chars.len()
                            ));
                        }
                        Ok(Value::Char(chars[(pos - 1) as usize]))
                    }
                    _ => Err("Операция индексирования применима только к таблицам и строкам".to_string()),
                }
            }
            Expr::Slice { target, start, end } => {
                let base = self.eval_expr(target, robot, ops_count)?;
                let s = match base {
                    Value::String(s) => s,
                    Value::Char(c) => c.to_string(),
                    _ => return Err("Срез [:] применим только к строкам".to_string()),
                };
                let chars: Vec<char> = s.chars().collect();
                let len = chars.len() as i64;
                let from = match start {
                    Some(e) => self.eval_expr(e, robot, ops_count)?.as_int()?,
                    None => 1,
                };
                let to = match end {
                    Some(e) => self.eval_expr(e, robot, ops_count)?.as_int()?,
                    None => len,
                };
                if from > to || to < 1 || from > len {
                    return Ok(Value::String(String::new()));
                }
                let lo = from.max(1) as usize - 1;
                let hi = to.min(len) as usize - 1;
                let sliced: String = chars[lo..=hi].iter().collect();
                Ok(Value::String(sliced))
            }
            Expr::FnCall { name, args } => self.eval_fn_call(name, args, robot, ops_count),
            Expr::Unary { op, expr } => {
                let val = self.eval_expr(expr, robot, ops_count)?;
                match op {
                    UnOp::Neg => match val {
                        Value::Int(i) => i
                            .checked_neg()
                            .map(Value::Int)
                            .ok_or_else(|| "Переполнение целого числа при смене знака".to_string()),
                        Value::Float(f) => Ok(Value::Float(-f)),
                        _ => Err("Унарный минус применим только к числам".to_string()),
                    },
                    UnOp::Pos => match val {
                        Value::Int(_) | Value::Float(_) => Ok(val),
                        _ => Err("Унарный плюс применим только к числам".to_string()),
                    },
                    UnOp::Not => match val {
                        Value::Bool(b) => Ok(Value::Bool(!b)),
                        _ => Err("Логическое 'не' применимо только к логическим значениям".to_string()),
                    },
                }
            }
            Expr::Binary { op, left, right } => {
                // Short-circuit logical evaluation for 'и' / 'или'
                if *op == BinOp::And {
                    let l = self.eval_expr(left, robot, ops_count)?;
                    if !l.is_truthy() {
                        return Ok(Value::Bool(false));
                    }
                    let r = self.eval_expr(right, robot, ops_count)?;
                    return Ok(Value::Bool(r.is_truthy()));
                }
                if *op == BinOp::Or {
                    let l = self.eval_expr(left, robot, ops_count)?;
                    if l.is_truthy() {
                        return Ok(Value::Bool(true));
                    }
                    let r = self.eval_expr(right, robot, ops_count)?;
                    return Ok(Value::Bool(r.is_truthy()));
                }

                let left_val = self.eval_expr(left, robot, ops_count)?;
                let right_val = self.eval_expr(right, robot, ops_count)?;

                match op {
                    BinOp::Add => match (&left_val, &right_val) {
                        (Value::Int(a), Value::Int(b)) => a
                            .checked_add(*b)
                            .map(Value::Int)
                            .ok_or_else(|| "Переполнение целого числа при сложении".to_string()),
                        (Value::Float(a), Value::Float(b)) => Ok(Value::Float(a + b)),
                        (Value::Int(a), Value::Float(b)) => Ok(Value::Float(*a as f64 + b)),
                        (Value::Float(a), Value::Int(b)) => Ok(Value::Float(a + *b as f64)),
                        (Value::String(a), Value::String(b)) => Ok(Value::String(format!("{}{}", a, b))),
                        (Value::String(a), Value::Char(b)) => Ok(Value::String(format!("{}{}", a, b))),
                        (Value::Char(a), Value::String(b)) => Ok(Value::String(format!("{}{}", a, b))),
                        (Value::Char(a), Value::Char(b)) => Ok(Value::String(format!("{}{}", a, b))),
                        _ => Err("Несовместимые типы для сложения".to_string()),
                    },
                    BinOp::Sub => match (&left_val, &right_val) {
                        (Value::Int(a), Value::Int(b)) => a
                            .checked_sub(*b)
                            .map(Value::Int)
                            .ok_or_else(|| "Переполнение целого числа при вычитании".to_string()),
                        (Value::Float(a), Value::Float(b)) => Ok(Value::Float(a - b)),
                        (Value::Int(a), Value::Float(b)) => Ok(Value::Float(*a as f64 - b)),
                        (Value::Float(a), Value::Int(b)) => Ok(Value::Float(a - *b as f64)),
                        _ => Err("Несовместимые типы для вычитания".to_string()),
                    },
                    BinOp::Mul => match (&left_val, &right_val) {
                        (Value::Int(a), Value::Int(b)) => a
                            .checked_mul(*b)
                            .map(Value::Int)
                            .ok_or_else(|| "Переполнение целого числа при умножении".to_string()),
                        (Value::Float(a), Value::Float(b)) => Ok(Value::Float(a * b)),
                        (Value::Int(a), Value::Float(b)) => Ok(Value::Float(*a as f64 * b)),
                        (Value::Float(a), Value::Int(b)) => Ok(Value::Float(a * *b as f64)),
                        _ => Err("Несовместимые типы для умножения".to_string()),
                    },
                    BinOp::Div => {
                        let a = left_val.as_float()?;
                        let b = right_val.as_float()?;
                        if b == 0.0 {
                            return Err("Деление на ноль".to_string());
                        }
                        Ok(Value::Float(a / b))
                    }
                    BinOp::IntDiv => {
                        let a = left_val.as_int()?;
                        let b = right_val.as_int()?;
                        if b == 0 {
                            return Err("Деление на ноль (div)".to_string());
                        }
                        a.checked_div_euclid(b)
                            .map(Value::Int)
                            .ok_or_else(|| "Переполнение целого числа (div)".to_string())
                    }
                    BinOp::Mod => {
                        let a = left_val.as_int()?;
                        let b = right_val.as_int()?;
                        if b == 0 {
                            return Err("Деление на ноль (mod)".to_string());
                        }
                        a.checked_rem_euclid(b)
                            .map(Value::Int)
                            .ok_or_else(|| "Переполнение целого числа (mod)".to_string())
                    }
                    BinOp::Pow => match (&left_val, &right_val) {
                        (Value::Int(a), Value::Int(b)) if *b >= 0 => {
                            if let Ok(exp) = u32::try_from(*b) {
                                a.checked_pow(exp)
                                    .map(Value::Int)
                                    .ok_or_else(|| "Переполнение целого числа при возведении в степень".to_string())
                            } else {
                                Ok(Value::Float((*a as f64).powf(*b as f64)))
                            }
                        }
                        _ => {
                            let a = left_val.as_float()?;
                            let b = right_val.as_float()?;
                            Ok(Value::Float(a.powf(b)))
                        }
                    },
                    BinOp::Equal => Ok(Value::Bool(values_equal(&left_val, &right_val))),
                    BinOp::NotEqual => Ok(Value::Bool(!values_equal(&left_val, &right_val))),
                    BinOp::Less => Ok(Value::Bool(values_cmp(&left_val, &right_val)? == std::cmp::Ordering::Less)),
                    BinOp::Greater => Ok(Value::Bool(values_cmp(&left_val, &right_val)? == std::cmp::Ordering::Greater)),
                    BinOp::LessEq => Ok(Value::Bool(values_cmp(&left_val, &right_val)? != std::cmp::Ordering::Greater)),
                    BinOp::GreaterEq => Ok(Value::Bool(values_cmp(&left_val, &right_val)? != std::cmp::Ordering::Less)),
                    BinOp::And | BinOp::Or => unreachable!(),
                }
            }
        }
    }

    fn try_exec_builtin_proc(
        &mut self,
        lower_name: &str,
        args: &[Expr],
        robot: &mut RobotField,
        ops_count: &mut usize,
    ) -> Result<bool, String> {
        match lower_name {
            "вставить" | "insert" => {
                if args.len() != 3 {
                    return Err("Процедура 'вставить' принимает 3 аргумента: (фрагмент, строка, позиция)".to_string());
                }
                let frag = self.eval_expr(&args[0], robot, ops_count)?.to_string();
                let target_var = match &args[1] {
                    Expr::Var(v) => v.clone(),
                    _ => return Err("Второй аргумент 'вставить' должен быть строковой переменной".to_string()),
                };
                let s = self.eval_expr(&args[1], robot, ops_count)?.to_string();
                let pos = self.eval_expr(&args[2], robot, ops_count)?.as_int()?;
                let mut chars: Vec<char> = s.chars().collect();
                let insert_idx = (pos - 1).clamp(0, chars.len() as i64) as usize;
                let frag_chars: Vec<char> = frag.chars().collect();
                chars.splice(insert_idx..insert_idx, frag_chars);
                let updated: String = chars.into_iter().collect();
                self.set_var(&target_var, Value::String(updated));
                Ok(true)
            }
            "удалить" | "delete" => {
                if args.len() != 3 {
                    return Err("Процедура 'удалить' принимает 3 аргумента: (строка, позиция, количество)".to_string());
                }
                let target_var = match &args[0] {
                    Expr::Var(v) => v.clone(),
                    _ => return Err("Первый аргумент 'удалить' должен быть строковой переменной".to_string()),
                };
                let s = self.eval_expr(&args[0], robot, ops_count)?.to_string();
                let pos = self.eval_expr(&args[1], robot, ops_count)?.as_int()?;
                let count = self.eval_expr(&args[2], robot, ops_count)?.as_int()?.max(0) as usize;
                let mut chars: Vec<char> = s.chars().collect();
                let start = (pos - 1).max(0) as usize;
                if start < chars.len() {
                    let end = (start + count).min(chars.len());
                    chars.drain(start..end);
                }
                let updated: String = chars.into_iter().collect();
                self.set_var(&target_var, Value::String(updated));
                Ok(true)
            }
            "заменить" | "replace" => {
                if args.len() < 3 {
                    return Err("Процедура 'заменить' принимает 3 или 4 аргумента".to_string());
                }
                let target_var = match &args[0] {
                    Expr::Var(v) => v.clone(),
                    _ => return Err("Первый аргумент 'заменить' должен быть строковой переменной".to_string()),
                };
                let s = self.eval_expr(&args[0], robot, ops_count)?.to_string();
                let old = self.eval_expr(&args[1], robot, ops_count)?.to_string();
                let new = self.eval_expr(&args[2], robot, ops_count)?.to_string();
                let replace_all = if args.len() >= 4 {
                    self.eval_expr(&args[3], robot, ops_count)?.is_truthy()
                } else {
                    true
                };
                let updated = if replace_all {
                    s.replace(&old, &new)
                } else {
                    s.replacen(&old, &new, 1)
                };
                self.set_var(&target_var, Value::String(updated));
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    fn eval_fn_call(
        &mut self,
        name: &str,
        args: &[Expr],
        robot: &mut RobotField,
        ops_count: &mut usize,
    ) -> Result<Value, String> {
        let lower = Self::key(name);

        // User-defined function takes precedence only if not shadowing built-in OR if defined explicitly
        if self.subroutines.contains_key(&lower) {
            return self.eval_user_fn_call(&lower, args, robot, ops_count);
        }

        // Special 2-arg conversion functions that write `рез лог ok`
        if matches!(lower.as_str(), "лит_в_цел" | "str_to_int") {
            if args.is_empty() || args.len() > 2 {
                return Err("Функция 'лит_в_цел' принимает 1 или 2 аргумента".to_string());
            }
            let s = self.eval_expr(&args[0], robot, ops_count)?.to_string();
            let parsed = s.trim().parse::<i64>();
            if args.len() == 2 {
                if let Expr::Var(ok_var) = &args[1] {
                    self.set_var(ok_var, Value::Bool(parsed.is_ok()));
                } else {
                    return Err("Второй аргумент 'лит_в_цел' должен быть переменной".to_string());
                }
                return Ok(Value::Int(parsed.unwrap_or(0)));
            }
            return parsed
                .map(Value::Int)
                .map_err(|_| format!("Не удалось преобразовать '{}' в целое число", s));
        }

        if matches!(lower.as_str(), "лит_в_вещ" | "str_to_float") {
            if args.is_empty() || args.len() > 2 {
                return Err("Функция 'лит_в_вещ' принимает 1 или 2 аргумента".to_string());
            }
            let s = self.eval_expr(&args[0], robot, ops_count)?.to_string();
            let parsed = s.trim().replace(',', ".").parse::<f64>();
            if args.len() == 2 {
                if let Expr::Var(ok_var) = &args[1] {
                    self.set_var(ok_var, Value::Bool(parsed.is_ok()));
                } else {
                    return Err("Второй аргумент 'лит_в_вещ' должен быть переменной".to_string());
                }
                return Ok(Value::Float(parsed.unwrap_or(0.0)));
            }
            return parsed
                .map(Value::Float)
                .map_err(|_| format!("Не удалось преобразовать '{}' в вещественное число", s));
        }

        // Evaluate all arguments eagerly for standard functions
        let mut vals = Vec::with_capacity(args.len());
        for a in args {
            vals.push(self.eval_expr(a, robot, ops_count)?);
        }

        let check_arity = |n: usize| -> Result<(), String> {
            if vals.len() != n {
                Err(format!(
                    "Функция '{}' ожидает {} аргумент(а/ов), получено {}",
                    name,
                    n,
                    vals.len()
                ))
            } else {
                Ok(())
            }
        };

        match lower.as_str() {
            "abs" => {
                check_arity(1)?;
                match vals[0] {
                    Value::Int(i) => i
                        .checked_abs()
                        .map(Value::Int)
                        .ok_or_else(|| "Переполнение abs".to_string()),
                    Value::Float(f) => Ok(Value::Float(f.abs())),
                    _ => Err("abs ожидает число".to_string()),
                }
            }
            "iabs" => {
                check_arity(1)?;
                vals[0]
                    .as_int()?
                    .checked_abs()
                    .map(Value::Int)
                    .ok_or_else(|| "Переполнение iabs".to_string())
            }
            "int" => {
                check_arity(1)?;
                match &vals[0] {
                    Value::Int(i) => Ok(Value::Int(*i)),
                    Value::Float(f) => Ok(Value::Int(f.floor() as i64)),
                    _ => Err("int ожидает число".to_string()),
                }
            }
            "float" => {
                check_arity(1)?;
                Ok(Value::Float(vals[0].as_float()?))
            }
            "str" | "цел_в_лит" | "вещ_в_лит" | "int_to_str" | "float_to_str" => {
                check_arity(1)?;
                Ok(Value::String(vals[0].to_string()))
            }
            "round" | "округл" => {
                check_arity(1)?;
                Ok(Value::Int(vals[0].as_float()?.round() as i64))
            }
            "sign" => {
                check_arity(1)?;
                match vals[0] {
                    Value::Int(i) => Ok(Value::Int(i.signum())),
                    Value::Float(f) => Ok(Value::Int(if f > 0.0 {
                        1
                    } else if f < 0.0 {
                        -1
                    } else {
                        0
                    })),
                    _ => Err("sign ожидает число".to_string()),
                }
            }
            "div" => {
                check_arity(2)?;
                let a = vals[0].as_int()?;
                let b = vals[1].as_int()?;
                if b == 0 {
                    return Err("Деление на ноль (div)".to_string());
                }
                a.checked_div_euclid(b)
                    .map(Value::Int)
                    .ok_or_else(|| "Переполнение div".to_string())
            }
            "mod" => {
                check_arity(2)?;
                let a = vals[0].as_int()?;
                let b = vals[1].as_int()?;
                if b == 0 {
                    return Err("Деление на ноль (mod)".to_string());
                }
                a.checked_rem_euclid(b)
                    .map(Value::Int)
                    .ok_or_else(|| "Переполнение mod".to_string())
            }
            "sqrt" => {
                check_arity(1)?;
                let x = vals[0].as_float()?;
                if x < 0.0 {
                    return Err("Квадратный корень из отрицательного числа".to_string());
                }
                Ok(Value::Float(x.sqrt()))
            }
            "sin" => {
                check_arity(1)?;
                Ok(Value::Float(vals[0].as_float()?.sin()))
            }
            "cos" => {
                check_arity(1)?;
                Ok(Value::Float(vals[0].as_float()?.cos()))
            }
            "tg" | "tan" => {
                check_arity(1)?;
                Ok(Value::Float(vals[0].as_float()?.tan()))
            }
            "ctg" => {
                check_arity(1)?;
                let t = vals[0].as_float()?.tan();
                if t == 0.0 {
                    return Err("ctg не определен (деление на ноль)".to_string());
                }
                Ok(Value::Float(1.0 / t))
            }
            "arcsin" => {
                check_arity(1)?;
                let x = vals[0].as_float()?;
                if !(-1.0..=1.0).contains(&x) {
                    return Err("Аргумент arcsin должен быть в [-1, 1]".to_string());
                }
                Ok(Value::Float(x.asin()))
            }
            "arccos" => {
                check_arity(1)?;
                let x = vals[0].as_float()?;
                if !(-1.0..=1.0).contains(&x) {
                    return Err("Аргумент arccos должен быть в [-1, 1]".to_string());
                }
                Ok(Value::Float(x.acos()))
            }
            "arctg" | "atan" => {
                check_arity(1)?;
                Ok(Value::Float(vals[0].as_float()?.atan()))
            }
            "ln" => {
                check_arity(1)?;
                let x = vals[0].as_float()?;
                if x <= 0.0 {
                    return Err("Аргумент ln должен быть положительным".to_string());
                }
                Ok(Value::Float(x.ln()))
            }
            "lg" => {
                check_arity(1)?;
                let x = vals[0].as_float()?;
                if x <= 0.0 {
                    return Err("Аргумент lg должен быть положительным".to_string());
                }
                Ok(Value::Float(x.log10()))
            }
            "exp" => {
                check_arity(1)?;
                Ok(Value::Float(vals[0].as_float()?.exp()))
            }
            "min" => {
                if vals.is_empty() {
                    return Err("Функция 'min' требует хотя бы 1 аргумент".to_string());
                }
                let mut best = vals[0].clone();
                for v in vals.iter().skip(1) {
                    if values_cmp(v, &best)? == std::cmp::Ordering::Less {
                        best = v.clone();
                    }
                }
                Ok(best)
            }
            "max" => {
                if vals.is_empty() {
                    return Err("Функция 'max' требует хотя бы 1 аргумент".to_string());
                }
                let mut best = vals[0].clone();
                for v in vals.iter().skip(1) {
                    if values_cmp(v, &best)? == std::cmp::Ordering::Greater {
                        best = v.clone();
                    }
                }
                Ok(best)
            }
            "imin" => {
                if vals.is_empty() {
                    return Err("Функция 'imin' требует хотя бы 1 аргумент".to_string());
                }
                let mut best = vals[0].as_int()?;
                for v in vals.iter().skip(1) {
                    best = best.min(v.as_int()?);
                }
                Ok(Value::Int(best))
            }
            "imax" => {
                if vals.is_empty() {
                    return Err("Функция 'imax' требует хотя бы 1 аргумент".to_string());
                }
                let mut best = vals[0].as_int()?;
                for v in vals.iter().skip(1) {
                    best = best.max(v.as_int()?);
                }
                Ok(Value::Int(best))
            }
            "rnd" | "rand" => {
                check_arity(1)?;
                let x = vals[0].as_float()?;
                let r = (self.next_rand_u64() as f64) / (u64::MAX as f64 + 1.0);
                Ok(Value::Float(r * x))
            }
            "irnd" | "irand" => {
                if vals.len() == 1 {
                    let hi = vals[0].as_int()?;
                    if hi < 1 {
                        return Err("Аргумент irnd должен быть >= 1".to_string());
                    }
                    let r = (self.next_rand_u64() % (hi as u64)) as i64 + 1;
                    Ok(Value::Int(r))
                } else if vals.len() == 2 {
                    let lo = vals[0].as_int()?;
                    let hi = vals[1].as_int()?;
                    if hi < lo {
                        return Err("Верхняя граница irnd меньше нижней".to_string());
                    }
                    let span = (hi - lo) as u64 + 1;
                    let r = lo + (self.next_rand_u64() % span) as i64;
                    Ok(Value::Int(r))
                } else {
                    Err("irnd ожидает 1 или 2 аргумента".to_string())
                }
            }
            "длин" | "len" => {
                check_arity(1)?;
                match &vals[0] {
                    Value::String(s) => Ok(Value::Int(s.chars().count() as i64)),
                    Value::Char(_) => Ok(Value::Int(1)),
                    Value::Array { data, .. } => Ok(Value::Int(data.len() as i64)),
                    _ => Err("Функция 'длин' ожидает строку или таблицу".to_string()),
                }
            }
            "поз" | "pos" => {
                check_arity(2)?;
                let sub = vals[0].to_string();
                let s = vals[1].to_string();
                if sub.is_empty() {
                    return Ok(Value::Int(1));
                }
                if let Some(byte_idx) = s.find(&sub) {
                    let char_idx = s[..byte_idx].chars().count() as i64 + 1;
                    Ok(Value::Int(char_idx))
                } else {
                    Ok(Value::Int(0))
                }
            }
            "код" | "ord" | "юникод" => {
                check_arity(1)?;
                let c = match &vals[0] {
                    Value::Char(ch) => *ch,
                    Value::String(s) => s
                        .chars()
                        .next()
                        .ok_or_else(|| "Пустая строка для функции 'код'".to_string())?,
                    _ => return Err("Функция 'код' ожидает символ".to_string()),
                };
                Ok(Value::Int((c as u32) as i64))
            }
            "символ" | "chr" | "из_юникода" => {
                check_arity(1)?;
                let code = vals[0].as_int()?;
                let ch = u32::try_from(code)
                    .ok()
                    .and_then(char::from_u32)
                    .ok_or_else(|| format!("Некорректный код символа: {}", code))?;
                Ok(Value::Char(ch))
            }
            "верхний_регистр" | "upper" => {
                check_arity(1)?;
                Ok(Value::String(vals[0].to_string().to_uppercase()))
            }
            "нижний_регистр" | "lower" => {
                check_arity(1)?;
                Ok(Value::String(vals[0].to_string().to_lowercase()))
            }
            "температура" | "temperature" => {
                check_arity(0)?;
                Ok(Value::Float(robot.get_temperature()))
            }
            "радиация" | "radiation" => {
                check_arity(0)?;
                Ok(Value::Float(robot.get_radiation()))
            }
            _ => Err(format!("Неизвестная функция '{}'", name)),
        }
    }
}

impl Value {
    pub fn default_for(vt: &VarType) -> Self {
        match vt {
            VarType::Cel => Value::Int(0),
            VarType::Veshch => Value::Float(0.0),
            VarType::Log => Value::Bool(false),
            VarType::Sim => Value::Char(' '),
            VarType::Lit => Value::String(String::new()),
        }
    }

    pub fn is_truthy(&self) -> bool {
        match self {
            Value::Bool(b) => *b,
            Value::Int(i) => *i != 0,
            Value::Float(f) => *f != 0.0,
            Value::Char(c) => *c != '\0',
            Value::String(s) => !s.is_empty(),
            Value::Array { data, .. } => !data.is_empty(),
        }
    }

    pub fn as_int(&self) -> Result<i64, String> {
        match self {
            Value::Int(i) => Ok(*i),
            Value::Float(f) => Ok(*f as i64),
            _ => Err("Ожидалось целое число".to_string()),
        }
    }

    pub fn as_float(&self) -> Result<f64, String> {
        match self {
            Value::Int(i) => Ok(*i as f64),
            Value::Float(f) => Ok(*f),
            _ => Err("Ожидалось число".to_string()),
        }
    }
}

fn values_equal(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Int(x), Value::Int(y)) => x == y,
        (Value::Float(x), Value::Float(y)) => x == y,
        (Value::Int(x), Value::Float(y)) => (*x as f64) == *y,
        (Value::Float(x), Value::Int(y)) => *x == (*y as f64),
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::Char(x), Value::Char(y)) => x == y,
        (Value::String(x), Value::String(y)) => x == y,
        (Value::Char(c), Value::String(s)) | (Value::String(s), Value::Char(c)) => {
            s.chars().count() == 1 && s.chars().next() == Some(*c)
        }
        (Value::Array { bounds: b1, data: d1, .. }, Value::Array { bounds: b2, data: d2, .. }) => {
            b1 == b2 && d1.len() == d2.len() && d1.iter().zip(d2.iter()).all(|(x, y)| values_equal(x, y))
        }
        _ => false,
    }
}

fn values_cmp(a: &Value, b: &Value) -> Result<std::cmp::Ordering, String> {
    match (a, b) {
        (Value::Int(x), Value::Int(y)) => Ok(x.cmp(y)),
        (Value::Int(_) | Value::Float(_), Value::Int(_) | Value::Float(_)) => {
            let fx = a.as_float()?;
            let fy = b.as_float()?;
            fx.partial_cmp(&fy)
                .ok_or_else(|| "Невозможно сравнить NaN значение".to_string())
        }
        (Value::Char(x), Value::Char(y)) => Ok(x.cmp(y)),
        (Value::String(x), Value::String(y)) => Ok(x.cmp(y)),
        (Value::Char(c), Value::String(s)) => Ok(c.to_string().as_str().cmp(s.as_str())),
        (Value::String(s), Value::Char(c)) => Ok(s.as_str().cmp(c.to_string().as_str())),
        _ => Err("Несовместимые типы для сравнения".to_string()),
    }
}

fn compute_flat_index(name: &str, bounds: &[(i64, i64)], indices: &[i64]) -> Result<usize, String> {
    if bounds.len() != indices.len() {
        return Err(format!(
            "Таблица '{}' имеет размерность {}, передано {} индекс(а/ов)",
            name,
            bounds.len(),
            indices.len()
        ));
    }
    let mut flat: usize = 0;
    for ((lo, hi), &idx) in bounds.iter().zip(indices.iter()) {
        if idx < *lo || idx > *hi {
            return Err(format!(
                "Индекс {} вне границ [{}:{}] таблицы '{}'",
                idx, lo, hi, name
            ));
        }
        let dim = (*hi - *lo + 1) as usize;
        flat = flat * dim + (idx - *lo) as usize;
    }
    Ok(flat)
}

fn format_print_value(val: &Value, width: Option<usize>, precision: Option<usize>) -> String {
    let raw = match (val, precision) {
        (Value::Float(f), Some(p)) => format!("{:.*}", p, f),
        (Value::Int(i), Some(p)) => format!("{:.*}", p, *i as f64),
        _ => val.to_string(),
    };
    if let Some(w) = width {
        let char_len = raw.chars().count();
        if char_len < w {
            let mut padded = " ".repeat(w - char_len);
            padded.push_str(&raw);
            return padded;
        }
    }
    raw
}

struct Compiler {
    instructions: Vec<Instruction>,
    subroutines: HashMap<String, CompiledSub>,
    pending_calls: Vec<(String, usize)>, // (name, line)
    repeat_counter_alloc: usize,
    for_loop_alloc: usize,
    loop_break_stack: Vec<Vec<usize>>,
}

impl Compiler {
    fn new() -> Self {
        Self {
            instructions: Vec::new(),
            subroutines: HashMap::new(),
            pending_calls: Vec::new(),
            repeat_counter_alloc: 0,
            for_loop_alloc: 0,
            loop_break_stack: Vec::new(),
        }
    }

    fn compile_program(&mut self, program: &Program) -> Result<(), String> {
        // 1. Global declarations
        for g in &program.globals {
            self.compile_stmt(g, true)?;
        }

        // 2. Main entry preconditions ('дано')
        if let Some(ref main_alg) = program.main_alg {
            for (pre_expr, pre_line) in &main_alg.preconditions {
                self.instructions.push(Instruction::Line(*pre_line));
                self.instructions
                    .push(Instruction::Assert(pre_expr.clone(), *pre_line));
            }
        }

        // 3. Main body
        for stmt in &program.main_body {
            self.compile_stmt(stmt, false)?;
        }
        self.instructions.push(Instruction::Halt);

        // 4. Compile subroutines (allow calling any named subroutine including main if named)
        for sub in &program.subroutines {
            let key = sub.name.to_lowercase();
            let start_pc = self.instructions.len();
            self.subroutines.insert(
                key,
                CompiledSub {
                    name: sub.name.clone(),
                    start_pc,
                    params: sub.params.clone(),
                    return_type: sub.return_type.clone(),
                    preconditions: sub.preconditions.clone(),
                    postconditions: sub.postconditions.clone(),
                },
            );
            self.instructions.push(Instruction::Line(sub.line));
            for stmt in &sub.body {
                self.compile_stmt(stmt, false)?;
            }
            self.instructions.push(Instruction::Return);
        }

        // 5. Validate all static statement subroutine calls
        let builtin_procs = ["вставить", "insert", "удалить", "delete", "заменить", "replace"];
        for (name, line) in &self.pending_calls {
            let lower = name.to_lowercase();
            if !self.subroutines.contains_key(&lower) && !builtin_procs.contains(&lower.as_str()) {
                return Err(format!(
                    "Неизвестный алгоритм '{}' на строке {}",
                    name, line
                ));
            }
        }

        Ok(())
    }

    fn compile_stmt(&mut self, stmt: &Stmt, is_global: bool) -> Result<(), String> {
        match stmt {
            Stmt::RobotCmd { action, line } => {
                self.instructions.push(Instruction::Line(*line));
                self.instructions
                    .push(Instruction::RobotCmd(action.clone(), *line));
            }
            Stmt::VarDecl {
                items,
                var_type,
                line,
            } => {
                self.instructions.push(Instruction::Line(*line));
                self.instructions.push(Instruction::VarDecl {
                    items: items.clone(),
                    var_type: var_type.clone(),
                    is_global,
                    line: *line,
                });
            }
            Stmt::ArrayDecl {
                elem_type,
                decls,
                line,
            } => {
                self.instructions.push(Instruction::Line(*line));
                self.instructions.push(Instruction::ArrayDecl {
                    elem_type: elem_type.clone(),
                    decls: decls.clone(),
                    is_global,
                    line: *line,
                });
            }
            Stmt::Assign { var, expr, line } => {
                self.instructions.push(Instruction::Line(*line));
                self.instructions
                    .push(Instruction::Assign(var.clone(), expr.clone(), *line));
            }
            Stmt::AssignIndex {
                var,
                indices,
                expr,
                line,
            } => {
                self.instructions.push(Instruction::Line(*line));
                self.instructions.push(Instruction::AssignIndex {
                    var: var.clone(),
                    indices: indices.clone(),
                    expr: expr.clone(),
                    line: *line,
                });
            }
            Stmt::Assert { cond, line } => {
                self.instructions.push(Instruction::Line(*line));
                self.instructions
                    .push(Instruction::Assert(cond.clone(), *line));
            }
            Stmt::Input { vars, line } => {
                self.instructions.push(Instruction::Line(*line));
                self.instructions
                    .push(Instruction::Input(vars.clone(), *line));
            }
            Stmt::Print { items, line } => {
                self.instructions.push(Instruction::Line(*line));
                self.instructions
                    .push(Instruction::Print(items.clone(), *line));
            }
            Stmt::Call { name, args, line } => {
                self.instructions.push(Instruction::Line(*line));
                self.pending_calls.push((name.clone(), *line));
                self.instructions.push(Instruction::Call {
                    name: name.clone(),
                    args: args.clone(),
                    line: *line,
                });
            }
            Stmt::Break { line } => {
                self.instructions.push(Instruction::Line(*line));
                if let Some(breaks) = self.loop_break_stack.last_mut() {
                    let jump_pc = self.instructions.len();
                    self.instructions.push(Instruction::Jump(0)); // patched at loop end
                    breaks.push(jump_pc);
                } else {
                    self.instructions.push(Instruction::Return);
                }
            }
            Stmt::If {
                cond,
                then_branch,
                else_branch,
                line,
            } => {
                self.instructions.push(Instruction::Line(*line));
                let jump_false_idx = self.instructions.len();
                self.instructions
                    .push(Instruction::JumpIfFalse(cond.clone(), 0));

                for s in then_branch {
                    self.compile_stmt(s, false)?;
                }

                if let Some(else_stmts) = else_branch {
                    let jump_end_idx = self.instructions.len();
                    self.instructions.push(Instruction::Jump(0));

                    let else_start = self.instructions.len();
                    self.instructions[jump_false_idx] =
                        Instruction::JumpIfFalse(cond.clone(), else_start);

                    for s in else_stmts {
                        self.compile_stmt(s, false)?;
                    }

                    let end_idx = self.instructions.len();
                    self.instructions[jump_end_idx] = Instruction::Jump(end_idx);
                } else {
                    let end_idx = self.instructions.len();
                    self.instructions[jump_false_idx] =
                        Instruction::JumpIfFalse(cond.clone(), end_idx);
                }
            }
            Stmt::Choose {
                branches,
                else_branch,
                line,
            } => {
                self.instructions.push(Instruction::Line(*line));
                let mut end_jumps = Vec::new();
                for (cond, body) in branches {
                    let j_false = self.instructions.len();
                    self.instructions
                        .push(Instruction::JumpIfFalse(cond.clone(), 0));
                    for s in body {
                        self.compile_stmt(s, false)?;
                    }
                    let j_end = self.instructions.len();
                    self.instructions.push(Instruction::Jump(0));
                    end_jumps.push(j_end);
                    let next_branch = self.instructions.len();
                    self.instructions[j_false] =
                        Instruction::JumpIfFalse(cond.clone(), next_branch);
                }
                if let Some(else_stmts) = else_branch {
                    for s in else_stmts {
                        self.compile_stmt(s, false)?;
                    }
                }
                let end_pc = self.instructions.len();
                for j_end in end_jumps {
                    self.instructions[j_end] = Instruction::Jump(end_pc);
                }
            }
            Stmt::While { cond, body, line } => {
                self.loop_break_stack.push(Vec::new());
                let loop_top = self.instructions.len();
                self.instructions.push(Instruction::Line(*line));

                let jump_false_idx = self.instructions.len();
                self.instructions
                    .push(Instruction::JumpIfFalse(cond.clone(), 0));

                for s in body {
                    self.compile_stmt(s, false)?;
                }

                self.instructions.push(Instruction::Jump(loop_top));
                let loop_end = self.instructions.len();
                self.instructions[jump_false_idx] =
                    Instruction::JumpIfFalse(cond.clone(), loop_end);
                self.patch_breaks(loop_end);
            }
            Stmt::RepeatTimes { times, body, line } => {
                self.loop_break_stack.push(Vec::new());
                self.instructions.push(Instruction::Line(*line));
                let counter_idx = self.repeat_counter_alloc;
                self.repeat_counter_alloc += 1;

                let init_idx = self.instructions.len();
                self.instructions.push(Instruction::RepeatInit {
                    counter_idx,
                    times: times.clone(),
                    jump_if_zero: 0,
                });

                let loop_top = self.instructions.len();
                for s in body {
                    self.compile_stmt(s, false)?;
                }

                self.instructions.push(Instruction::RepeatNext {
                    counter_idx,
                    loop_top,
                });

                let loop_end = self.instructions.len();
                self.instructions[init_idx] = Instruction::RepeatInit {
                    counter_idx,
                    times: times.clone(),
                    jump_if_zero: loop_end,
                };
                self.patch_breaks(loop_end);
            }
            Stmt::RepeatUntil { body, cond, line } => {
                self.loop_break_stack.push(Vec::new());
                let loop_top = self.instructions.len();
                self.instructions.push(Instruction::Line(*line));

                for s in body {
                    self.compile_stmt(s, false)?;
                }

                let j_end = self.instructions.len();
                self.instructions
                    .push(Instruction::JumpIfTrue(cond.clone(), 0));
                self.instructions.push(Instruction::Jump(loop_top));
                let loop_end = self.instructions.len();
                self.instructions[j_end] = Instruction::JumpIfTrue(cond.clone(), loop_end);
                self.patch_breaks(loop_end);
            }
            Stmt::InfiniteLoop { body, line } => {
                self.loop_break_stack.push(Vec::new());
                let loop_top = self.instructions.len();
                self.instructions.push(Instruction::Line(*line));
                for s in body {
                    self.compile_stmt(s, false)?;
                }
                self.instructions.push(Instruction::Jump(loop_top));
                let loop_end = self.instructions.len();
                self.patch_breaks(loop_end);
            }
            Stmt::For {
                var,
                from,
                to,
                step,
                body,
                line,
            } => {
                self.loop_break_stack.push(Vec::new());
                self.instructions.push(Instruction::Line(*line));
                let loop_id = self.for_loop_alloc;
                self.for_loop_alloc += 1;

                let init_idx = self.instructions.len();
                self.instructions.push(Instruction::ForInit {
                    loop_id,
                    var: var.clone(),
                    from: from.clone(),
                    to: to.clone(),
                    step: step.clone(),
                    jump_if_empty: 0,
                });

                let loop_top = self.instructions.len();
                for s in body {
                    self.compile_stmt(s, false)?;
                }

                self.instructions.push(Instruction::ForNext {
                    loop_id,
                    var: var.clone(),
                    loop_top,
                });

                let loop_end = self.instructions.len();
                self.instructions[init_idx] = Instruction::ForInit {
                    loop_id,
                    var: var.clone(),
                    from: from.clone(),
                    to: to.clone(),
                    step: step.clone(),
                    jump_if_empty: loop_end,
                };
                self.patch_breaks(loop_end);
            }
        }
        Ok(())
    }

    fn patch_breaks(&mut self, loop_end: usize) {
        if let Some(breaks) = self.loop_break_stack.pop() {
            for pc in breaks {
                self.instructions[pc] = Instruction::Jump(loop_end);
            }
        }
    }
}
