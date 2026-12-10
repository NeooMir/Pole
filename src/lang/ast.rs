use crate::robot::Direction;

#[derive(Debug, Clone, PartialEq)]
pub enum VarType {
    Cel,
    Veshch,
    Log,
    Sim,
    Lit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParamMode {
    Arg,
    Rez,
    ArgRez,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParamDecl {
    pub mode: ParamMode,
    pub var_type: VarType,
    pub is_array: bool,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    IntDiv,
    Mod,
    Pow,
    Equal,
    NotEqual,
    Less,
    Greater,
    LessEq,
    GreaterEq,
    And,
    Or,
}

#[derive(Debug, Clone, PartialEq)]
pub enum UnOp {
    Neg,
    Pos,
    Not,
}

#[derive(Debug, Clone, PartialEq)]
pub enum RobotAction {
    Vlevo,
    Vpravo,
    Vverh,
    Vniz,
    Zakrasit,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PrintItem {
    Expr {
        expr: Expr,
        width: Option<Expr>,
        precision: Option<Expr>,
    },
    Newline,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Int(i64),
    Float(f64),
    Bool(bool),
    Char(char),
    String(String),
    Var(String),
    Index {
        target: Box<Expr>,
        indices: Vec<Expr>,
    },
    Slice {
        target: Box<Expr>,
        start: Option<Box<Expr>>,
        end: Option<Box<Expr>>,
    },
    FnCall {
        name: String,
        args: Vec<Expr>,
    },
    Binary {
        op: BinOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    Unary {
        op: UnOp,
        expr: Box<Expr>,
    },
    // Robot sensors
    RobotWallCheck {
        dir: Direction,
        expect_wall: bool,
    },
    RobotPaintedCheck {
        expect_painted: bool,
    },
    RobotTemperature,
    RobotRadiation,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Stmt {
    RobotCmd {
        action: RobotAction,
        line: usize,
    },
    Assign {
        var: String,
        expr: Expr,
        line: usize,
    },
    AssignIndex {
        var: String,
        indices: Vec<Expr>,
        expr: Expr,
        line: usize,
    },
    VarDecl {
        items: Vec<(String, Option<Expr>)>,
        var_type: VarType,
        line: usize,
    },
    ArrayDecl {
        elem_type: VarType,
        decls: Vec<(String, Vec<(Expr, Expr)>)>,
        line: usize,
    },
    If {
        cond: Expr,
        then_branch: Vec<Stmt>,
        else_branch: Option<Vec<Stmt>>,
        line: usize,
    },
    Choose {
        branches: Vec<(Expr, Vec<Stmt>)>,
        else_branch: Option<Vec<Stmt>>,
        line: usize,
    },
    While {
        cond: Expr,
        body: Vec<Stmt>,
        line: usize,
    },
    RepeatTimes {
        times: Expr,
        body: Vec<Stmt>,
        line: usize,
    },
    RepeatUntil {
        body: Vec<Stmt>,
        cond: Expr,
        line: usize,
    },
    InfiniteLoop {
        body: Vec<Stmt>,
        line: usize,
    },
    For {
        var: String,
        from: Expr,
        to: Expr,
        step: Option<Expr>,
        body: Vec<Stmt>,
        line: usize,
    },
    Break {
        line: usize,
    },
    Assert {
        cond: Expr,
        line: usize,
    },
    Input {
        vars: Vec<Expr>,
        line: usize,
    },
    Print {
        items: Vec<PrintItem>,
        line: usize,
    },
    Call {
        name: String,
        args: Vec<Expr>,
        line: usize,
    },
}

#[derive(Debug, Clone)]
pub struct Subroutine {
    pub name: String,
    pub return_type: Option<VarType>,
    pub params: Vec<ParamDecl>,
    pub preconditions: Vec<(Expr, usize)>,
    pub postconditions: Vec<(Expr, usize)>,
    pub body: Vec<Stmt>,
    pub line: usize,
}

#[derive(Debug, Clone)]
pub struct Program {
    pub uses_robot: bool,
    pub globals: Vec<Stmt>,
    pub main_body: Vec<Stmt>,
    pub main_alg: Option<Subroutine>,
    pub subroutines: Vec<Subroutine>,
}
