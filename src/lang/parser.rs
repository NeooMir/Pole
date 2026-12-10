use crate::lang::ast::*;
use crate::lang::token::{Token, TokenKind};
use crate::robot::Direction;

pub struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    pub fn new(tokens: Vec<Token>) -> Self {
        Self { tokens, pos: 0 }
    }

    fn peek(&self) -> &Token {
        &self.tokens[self.pos.min(self.tokens.len() - 1)]
    }

    fn peek_kind(&self) -> &TokenKind {
        &self.peek().kind
    }

    fn peek_next_kind(&self) -> Option<&TokenKind> {
        self.tokens.get(self.pos + 1).map(|t| &t.kind)
    }

    fn advance(&mut self) -> Token {
        let tok = self.peek().clone();
        if self.pos < self.tokens.len() {
            self.pos += 1;
        }
        tok
    }

    fn match_kind(&mut self, kind: &TokenKind) -> bool {
        if self.peek_kind() == kind {
            self.advance();
            true
        } else {
            false
        }
    }

    fn parse_ident_phrase(&mut self, err_msg: &str) -> Result<String, String> {
        let first_tok = self.expect(TokenKind::Ident(String::new()), err_msg)?;
        let line = first_tok.line;
        let mut parts = match first_tok.kind {
            TokenKind::Ident(n) => vec![n],
            _ => unreachable!(),
        };
        while self.peek().line == line {
            if let TokenKind::Ident(next_part) = self.peek_kind().clone() {
                parts.push(next_part);
                self.advance();
            } else {
                break;
            }
        }
        Ok(parts.join(" "))
    }

    fn expect(&mut self, expected: TokenKind, msg: &str) -> Result<Token, String> {
        let tok = self.peek().clone();
        if std::mem::discriminant(&tok.kind) == std::mem::discriminant(&expected) {
            self.advance();
            Ok(tok)
        } else {
            Err(format!("Ошибка на строке {}: {}, получено {:?}", tok.line, msg, tok.kind))
        }
    }

    fn parse_scalar_type(&mut self) -> Option<VarType> {
        match self.peek_kind() {
            TokenKind::Cel => { self.advance(); Some(VarType::Cel) }
            TokenKind::Veshch => { self.advance(); Some(VarType::Veshch) }
            TokenKind::Log => { self.advance(); Some(VarType::Log) }
            TokenKind::Sim => { self.advance(); Some(VarType::Sim) }
            TokenKind::Lit => { self.advance(); Some(VarType::Lit) }
            _ => None,
        }
    }

    fn parse_param_type(&mut self) -> Option<(VarType, bool)> {
        match self.peek_kind() {
            TokenKind::CelTab => { self.advance(); Some((VarType::Cel, true)) }
            TokenKind::VeshchTab => { self.advance(); Some((VarType::Veshch, true)) }
            TokenKind::LogTab => { self.advance(); Some((VarType::Log, true)) }
            TokenKind::SimTab => { self.advance(); Some((VarType::Sim, true)) }
            TokenKind::LitTab => { self.advance(); Some((VarType::Lit, true)) }
            TokenKind::Cel | TokenKind::Veshch | TokenKind::Log | TokenKind::Sim | TokenKind::Lit => {
                let vt = self.parse_scalar_type().unwrap();
                let is_arr = self.match_kind(&TokenKind::Tab);
                Some((vt, is_arr))
            }
            _ => None,
        }
    }

    pub fn parse_program(&mut self) -> Result<Program, String> {
        let mut uses_robot = false;
        let mut globals = Vec::new();
        let mut main_body = Vec::new();
        let mut main_alg: Option<Subroutine> = None;
        let mut subroutines = Vec::new();

        // Optional semicolons
        while self.match_kind(&TokenKind::Semicolon) {}

        // Check for 'исп ...' directives
        while self.peek_kind() == &TokenKind::Isp {
            self.advance();
            loop {
                match self.peek_kind().clone() {
                    TokenKind::Ident(name) => {
                        let lower = name.to_lowercase();
                        if lower == "робот" || lower == "robot" {
                            uses_robot = true;
                        }
                        self.advance();
                    }
                    _ => {
                        return Err(format!(
                            "Ошибка на строке {}: ожидалось имя исполнителя после 'исп'",
                            self.peek().line
                        ));
                    }
                }
                if !self.match_kind(&TokenKind::Comma) {
                    break;
                }
            }
            while self.match_kind(&TokenKind::Semicolon) {}
        }

        // Global variable / array declarations placed before 'алг'
        while matches!(
            self.peek_kind(),
            TokenKind::Cel
                | TokenKind::Veshch
                | TokenKind::Log
                | TokenKind::Sim
                | TokenKind::Lit
                | TokenKind::CelTab
                | TokenKind::VeshchTab
                | TokenKind::LogTab
                | TokenKind::SimTab
                | TokenKind::LitTab
        ) {
            globals.push(self.parse_var_or_array_decl()?);
            while self.match_kind(&TokenKind::Semicolon) {}
        }

        // Parse top-level algorithms ('алг ... нач ... кон')
        let mut found_alg = false;
        while self.peek_kind() == &TokenKind::Alg {
            found_alg = true;
            let alg_tok = self.advance();

            // Optional return type: 'алг цел ф(...)'
            let return_type = self.parse_scalar_type();

            // Algorithm name (single or multi-word identifier before '(', 'дано', 'надо', 'нач')
            let mut alg_name_parts = Vec::new();
            let alg_line = alg_tok.line;
            while let TokenKind::Ident(part) = self.peek_kind().clone() {
                if self.peek().line != alg_line {
                    break;
                }
                // Guard: if next token after Ident is ':=' or '[' or '=', user likely forgot 'нач'!
                if matches!(
                    self.peek_next_kind(),
                    Some(TokenKind::Assign | TokenKind::LBracket | TokenKind::Equal)
                ) {
                    break;
                }
                alg_name_parts.push(part);
                self.advance();
            }
            let alg_name = alg_name_parts.join(" ");

            // Optional parameter list '(арг цел x, рез цел y)'
            let params = if self.match_kind(&TokenKind::LParen) {
                self.parse_param_list()?
            } else {
                Vec::new()
            };

            // Optional 'дано' and 'надо' header clauses before 'нач'
            let mut preconditions = Vec::new();
            let mut postconditions = Vec::new();
            loop {
                match self.peek_kind() {
                    TokenKind::Dano => {
                        let line = self.advance().line;
                        let expr = self.parse_expr()?;
                        preconditions.push((expr, line));
                        while self.match_kind(&TokenKind::Semicolon) {}
                    }
                    TokenKind::Nado => {
                        let line = self.advance().line;
                        let expr = self.parse_expr()?;
                        postconditions.push((expr, line));
                        while self.match_kind(&TokenKind::Semicolon) {}
                    }
                    _ => break,
                }
            }

            self.expect(TokenKind::Nach, "Ожидалось 'нач' в теле алгоритма")?;
            let body = self.parse_stmt_list(&[TokenKind::Kon])?;
            self.expect(TokenKind::Kon, "Ожидалось 'кон' в конце алгоритма")?;

            let sub = Subroutine {
                name: alg_name.clone(),
                return_type,
                params,
                preconditions,
                postconditions,
                body: body.clone(),
                line: alg_tok.line,
            };

            if main_alg.is_none() {
                main_body = body;
                main_alg = Some(sub.clone());
                if !alg_name.is_empty() {
                    subroutines.push(sub);
                }
            } else {
                subroutines.push(sub);
            }

            while self.match_kind(&TokenKind::Semicolon) {}
        }

        if !found_alg {
            if self.peek_kind() == &TokenKind::Nach {
                self.advance();
                main_body = self.parse_stmt_list(&[TokenKind::Kon])?;
                self.expect(TokenKind::Kon, "Ожидалось 'кон'")?;
            } else {
                main_body = self.parse_stmt_list(&[TokenKind::Eof])?;
            }
        }

        Ok(Program {
            uses_robot,
            globals,
            main_body,
            main_alg,
            subroutines,
        })
    }

    fn parse_param_list(&mut self) -> Result<Vec<ParamDecl>, String> {
        let mut params = Vec::new();
        if self.match_kind(&TokenKind::RParen) {
            return Ok(params);
        }

        let mut cur_mode = ParamMode::Arg;
        let mut cur_type: Option<(VarType, bool)> = None;

        loop {
            while self.match_kind(&TokenKind::Semicolon) {
                cur_mode = ParamMode::Arg;
            }
            if self.match_kind(&TokenKind::RParen) {
                break;
            }

            // Optional parameter mode
            match self.peek_kind() {
                TokenKind::Arg => { self.advance(); cur_mode = ParamMode::Arg; }
                TokenKind::Rez => { self.advance(); cur_mode = ParamMode::Rez; }
                TokenKind::ArgRez => { self.advance(); cur_mode = ParamMode::ArgRez; }
                _ => {}
            }

            // Optional parameter type (reuses previous type after comma if omitted)
            if let Some(ty) = self.parse_param_type() {
                cur_type = Some(ty);
            }

            let (var_type, is_array) = cur_type.clone().ok_or_else(|| {
                format!(
                    "Ошибка на строке {}: ожидался тип параметра алгоритма",
                    self.peek().line
                )
            })?;

            let name = self.parse_ident_phrase("Ожидалось имя параметра")?;

            // Optional dummy bounds on array parameter e.g. a[1:n] or a[]
            let mut param_is_array = is_array;
            if self.match_kind(&TokenKind::LBracket) {
                param_is_array = true;
                while self.peek_kind() != &TokenKind::RBracket && self.peek_kind() != &TokenKind::Eof {
                    self.advance();
                }
                self.expect(TokenKind::RBracket, "Ожидалась закрывающая скобка ']'")?;
            }

            params.push(ParamDecl {
                mode: cur_mode,
                var_type,
                is_array: param_is_array,
                name,
            });

            if self.match_kind(&TokenKind::Comma) {
                continue;
            } else if self.match_kind(&TokenKind::Semicolon) {
                cur_mode = ParamMode::Arg;
                if self.match_kind(&TokenKind::RParen) {
                    break;
                }
                continue;
            } else {
                self.expect(TokenKind::RParen, "Ожидалась ')' или ',' в списке параметров")?;
                break;
            }
        }

        Ok(params)
    }

    fn parse_stmt_list(&mut self, stop_kinds: &[TokenKind]) -> Result<Vec<Stmt>, String> {
        let mut stmts = Vec::new();

        while !stop_kinds
            .iter()
            .any(|k| std::mem::discriminant(k) == std::mem::discriminant(self.peek_kind()))
        {
            while self.match_kind(&TokenKind::Semicolon) {}
            if stop_kinds
                .iter()
                .any(|k| std::mem::discriminant(k) == std::mem::discriminant(self.peek_kind()))
            {
                break;
            }
            if self.peek_kind() == &TokenKind::Eof {
                break;
            }

            let stmt = self.parse_stmt()?;
            stmts.push(stmt);
            while self.match_kind(&TokenKind::Semicolon) {}
        }

        Ok(stmts)
    }

    fn parse_stmt(&mut self) -> Result<Stmt, String> {
        let tok = self.peek().clone();
        match tok.kind {
            TokenKind::Vlevo => {
                self.advance();
                Ok(Stmt::RobotCmd { action: RobotAction::Vlevo, line: tok.line })
            }
            TokenKind::Vpravo => {
                self.advance();
                Ok(Stmt::RobotCmd { action: RobotAction::Vpravo, line: tok.line })
            }
            TokenKind::Vverh => {
                self.advance();
                Ok(Stmt::RobotCmd { action: RobotAction::Vverh, line: tok.line })
            }
            TokenKind::Vniz => {
                self.advance();
                Ok(Stmt::RobotCmd { action: RobotAction::Vniz, line: tok.line })
            }
            TokenKind::Zakrasit => {
                self.advance();
                Ok(Stmt::RobotCmd { action: RobotAction::Zakrasit, line: tok.line })
            }
            TokenKind::Cel
            | TokenKind::Veshch
            | TokenKind::Log
            | TokenKind::Sim
            | TokenKind::Lit
            | TokenKind::CelTab
            | TokenKind::VeshchTab
            | TokenKind::LogTab
            | TokenKind::SimTab
            | TokenKind::LitTab => self.parse_var_or_array_decl(),
            TokenKind::Esli => self.parse_if(),
            TokenKind::Vybor => self.parse_choose(),
            TokenKind::Nc => self.parse_loop(),
            TokenKind::Vyhod => {
                self.advance();
                Ok(Stmt::Break { line: tok.line })
            }
            TokenKind::Utv => {
                self.advance();
                let cond = self.parse_expr()?;
                Ok(Stmt::Assert { cond, line: tok.line })
            }
            TokenKind::Vvod => self.parse_input(),
            TokenKind::Vyvod => self.parse_print(),
            TokenKind::Znach => {
                self.advance();
                self.expect(TokenKind::Assign, "После 'знач' ожидалось ':='")?;
                let expr = self.parse_expr()?;
                Ok(Stmt::Assign {
                    var: "знач".to_string(),
                    expr,
                    line: tok.line,
                })
            }
            TokenKind::Ident(_) => {
                let name = self.parse_ident_phrase("Ожидалось имя алгоритма или переменной")?;
                match self.peek_kind() {
                    TokenKind::Assign => {
                        self.advance();
                        let expr = self.parse_expr()?;
                        Ok(Stmt::Assign { var: name, expr, line: tok.line })
                    }
                    TokenKind::LBracket => {
                        let indices = self.parse_bracket_indices()?;
                        self.expect(TokenKind::Assign, "После индекса массива ожидалось ':='")?;
                        let expr = self.parse_expr()?;
                        Ok(Stmt::AssignIndex {
                            var: name,
                            indices,
                            expr,
                            line: tok.line,
                        })
                    }
                    TokenKind::LParen => {
                        self.advance(); // consume '('
                        let args = self.parse_arg_list()?;
                        Ok(Stmt::Call { name, args, line: tok.line })
                    }
                    TokenKind::Equal => Err(format!(
                        "Ошибка на строке {}: для присваивания используйте ':=' вместо '='",
                        tok.line
                    )),
                    _ => Ok(Stmt::Call {
                        name,
                        args: Vec::new(),
                        line: tok.line,
                    }),
                }
            }
            _ => Err(format!(
                "Неожиданная инструкция на строке {}: {:?}",
                tok.line, tok.kind
            )),
        }
    }

    fn parse_bracket_indices(&mut self) -> Result<Vec<Expr>, String> {
        let mut indices = Vec::new();
        while self.match_kind(&TokenKind::LBracket) {
            loop {
                indices.push(self.parse_expr()?);
                if !self.match_kind(&TokenKind::Comma) {
                    break;
                }
            }
            self.expect(TokenKind::RBracket, "Ожидалась закрывающая скобка ']'")?;
        }
        Ok(indices)
    }

    fn parse_arg_list(&mut self) -> Result<Vec<Expr>, String> {
        let mut args = Vec::new();
        if self.match_kind(&TokenKind::RParen) {
            return Ok(args);
        }
        loop {
            args.push(self.parse_expr()?);
            if self.match_kind(&TokenKind::Comma) {
                continue;
            } else {
                break;
            }
        }
        self.expect(TokenKind::RParen, "Ожидалась ')' после аргументов")?;
        Ok(args)
    }

    fn parse_var_or_array_decl(&mut self) -> Result<Stmt, String> {
        let tok = self.peek().clone();
        let (var_type, mut is_array) = self.parse_param_type().unwrap();
        if self.peek_kind() == &TokenKind::LBracket {
            return Err(format!(
                "Ошибка на строке {}: ожидалось имя массива перед '['",
                self.peek().line
            ));
        }

        // Peek ahead: if first variable is followed by '[', or explicit '*таб', treat as ArrayDecl
        if !is_array {
            let mut look = self.pos;
            let line = self.peek().line;
            while let Some(t) = self.tokens.get(look) {
                if t.line != line || !matches!(t.kind, TokenKind::Ident(_)) {
                    break;
                }
                look += 1;
            }
            if matches!(self.tokens.get(look).map(|t| &t.kind), Some(TokenKind::LBracket)) {
                is_array = true;
            }
        }

        if is_array {
            let mut decls = Vec::new();
            loop {
                let name = self.parse_ident_phrase("Ожидалось имя таблицы/массива")?;
                self.expect(TokenKind::LBracket, "Ожидались границы массива '[от:до]'")?;
                let mut bounds = Vec::new();
                loop {
                    let first = self.parse_expr()?;
                    if self.match_kind(&TokenKind::Colon) {
                        let second = self.parse_expr()?;
                        bounds.push((first, second));
                    } else {
                        // Single-bound shorthand: a[n] -> 1..n
                        bounds.push((Expr::Int(1), first));
                    }
                    if !self.match_kind(&TokenKind::Comma) {
                        break;
                    }
                }
                self.expect(TokenKind::RBracket, "Ожидалась закрывающая скобка ']'")?;
                // Also support consecutive brackets a[1:n][1:m]
                while self.match_kind(&TokenKind::LBracket) {
                    let first = self.parse_expr()?;
                    if self.match_kind(&TokenKind::Colon) {
                        let second = self.parse_expr()?;
                        bounds.push((first, second));
                    } else {
                        bounds.push((Expr::Int(1), first));
                    }
                    self.expect(TokenKind::RBracket, "Ожидалась закрывающая скобка ']'")?;
                }

                decls.push((name, bounds));
                if !self.match_kind(&TokenKind::Comma) {
                    break;
                }
            }
            return Ok(Stmt::ArrayDecl {
                elem_type: var_type,
                decls,
                line: tok.line,
            });
        }

        let mut items = Vec::new();
        loop {
            let name = self.parse_ident_phrase("Ожидалось имя переменной")?;
            let init = if self.match_kind(&TokenKind::Assign) || self.match_kind(&TokenKind::Equal) {
                Some(self.parse_expr()?)
            } else {
                None
            };
            items.push((name, init));
            if !self.match_kind(&TokenKind::Comma) {
                break;
            }
        }

        Ok(Stmt::VarDecl {
            items,
            var_type,
            line: tok.line,
        })
    }

    fn parse_if(&mut self) -> Result<Stmt, String> {
        let if_tok = self.advance(); // consume 'если'
        let cond = self.parse_expr()?;
        self.expect(TokenKind::To, "Ожидалось 'то' после условия")?;

        let then_branch = self.parse_stmt_list(&[TokenKind::Inache, TokenKind::Vse])?;
        let else_branch = if self.match_kind(&TokenKind::Inache) {
            let branch = self.parse_stmt_list(&[TokenKind::Vse])?;
            Some(branch)
        } else {
            None
        };

        self.expect(TokenKind::Vse, "Ожидалось 'все' в конце условия 'если'")?;
        Ok(Stmt::If { cond, then_branch, else_branch, line: if_tok.line })
    }

    fn parse_choose(&mut self) -> Result<Stmt, String> {
        let tok = self.advance(); // consume 'выбор'
        let mut branches = Vec::new();

        while self.match_kind(&TokenKind::Pri) {
            let cond = self.parse_expr()?;
            self.expect(TokenKind::Colon, "Ожидалось ':' после условия 'при'")?;
            let body = self.parse_stmt_list(&[TokenKind::Pri, TokenKind::Inache, TokenKind::Vse])?;
            branches.push((cond, body));
        }

        let else_branch = if self.match_kind(&TokenKind::Inache) {
            let _ = self.match_kind(&TokenKind::Colon);
            Some(self.parse_stmt_list(&[TokenKind::Vse])?)
        } else {
            None
        };

        if branches.is_empty() && else_branch.is_none() {
            return Err(format!("Ошибка на строке {}: конструкция 'выбор' не содержит ни одной ветки 'при'", tok.line));
        }

        self.expect(TokenKind::Vse, "Ожидалось 'все' в конце блока 'выбор'")?;
        Ok(Stmt::Choose {
            branches,
            else_branch,
            line: tok.line,
        })
    }

    fn parse_loop(&mut self) -> Result<Stmt, String> {
        let nc_tok = self.advance(); // consume 'нц'

        match self.peek_kind() {
            TokenKind::Poka => {
                self.advance(); // consume 'пока'
                let cond = self.parse_expr()?;
                let body = self.parse_stmt_list(&[TokenKind::Kc])?;
                self.expect(TokenKind::Kc, "Ожидалось 'кц' в конце цикла")?;
                Ok(Stmt::While { cond, body, line: nc_tok.line })
            }
            TokenKind::Dlya => {
                self.advance(); // consume 'для'
                let var_name = self.parse_ident_phrase("Ожидалась переменная цикла")?;
                self.expect(TokenKind::Ot, "Ожидалось 'от'")?;
                let from = self.parse_expr()?;
                self.expect(TokenKind::Do, "Ожидалось 'до'")?;
                let to = self.parse_expr()?;

                let step = if self.match_kind(&TokenKind::Shag) {
                    Some(self.parse_expr()?)
                } else {
                    None
                };

                let body = self.parse_stmt_list(&[TokenKind::Kc])?;
                self.expect(TokenKind::Kc, "Ожидалось 'кц' в конце цикла")?;
                Ok(Stmt::For { var: var_name, from, to, step, body, line: nc_tok.line })
            }
            _ => {
                // Disambiguate 'нц <expr> раз ... кц' vs 'нц ... кц [при <cond>]' using speculative parse
                let saved_pos = self.pos;
                if let Ok(times_expr) = self.parse_expr() {
                    if self.match_kind(&TokenKind::Raz) {
                        let body = self.parse_stmt_list(&[TokenKind::Kc])?;
                        self.expect(TokenKind::Kc, "Ожидалось 'кц' в конце цикла")?;
                        return Ok(Stmt::RepeatTimes {
                            times: times_expr,
                            body,
                            line: nc_tok.line,
                        });
                    }
                }
                self.pos = saved_pos;

                let body = self.parse_stmt_list(&[TokenKind::Kc])?;
                self.expect(TokenKind::Kc, "Ожидалось 'кц' в конце цикла")?;
                if self.match_kind(&TokenKind::Pri) {
                    let cond = self.parse_expr()?;
                    Ok(Stmt::RepeatUntil {
                        body,
                        cond,
                        line: nc_tok.line,
                    })
                } else {
                    Ok(Stmt::InfiniteLoop {
                        body,
                        line: nc_tok.line,
                    })
                }
            }
        }
    }

    fn parse_input(&mut self) -> Result<Stmt, String> {
        let tok = self.advance(); // consume 'ввод'
        let mut vars = Vec::new();
        loop {
            let name = self.parse_ident_phrase("Ожидалось имя переменной после 'ввод'")?;
            if self.peek_kind() == &TokenKind::LBracket {
                let indices = self.parse_bracket_indices()?;
                vars.push(Expr::Index {
                    target: Box::new(Expr::Var(name)),
                    indices,
                });
            } else {
                vars.push(Expr::Var(name));
            }
            if !self.match_kind(&TokenKind::Comma) {
                break;
            }
        }
        Ok(Stmt::Input { vars, line: tok.line })
    }

    fn parse_print(&mut self) -> Result<Stmt, String> {
        let tok = self.advance(); // consume 'вывод'
        let mut items = Vec::new();

        loop {
            if self.match_kind(&TokenKind::Ns) {
                items.push(PrintItem::Newline);
            } else {
                let expr = self.parse_expr()?;
                let mut width = None;
                let mut precision = None;
                if self.match_kind(&TokenKind::Colon) {
                    width = Some(self.parse_expr()?);
                    if self.match_kind(&TokenKind::Colon) {
                        precision = Some(self.parse_expr()?);
                    }
                }
                items.push(PrintItem::Expr {
                    expr,
                    width,
                    precision,
                });
            }

            if self.match_kind(&TokenKind::Comma) {
                continue;
            } else {
                break;
            }
        }

        Ok(Stmt::Print { items, line: tok.line })
    }

    // Expressions
    pub fn parse_expr(&mut self) -> Result<Expr, String> {
        self.parse_or()
    }

    fn parse_or(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_and()?;

        while self.match_kind(&TokenKind::Ili) {
            let right = self.parse_and()?;
            left = Expr::Binary {
                op: BinOp::Or,
                left: Box::new(left),
                right: Box::new(right),
            };
        }

        Ok(left)
    }

    fn parse_and(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_equality()?;

        while self.match_kind(&TokenKind::I) {
            let right = self.parse_equality()?;
            left = Expr::Binary {
                op: BinOp::And,
                left: Box::new(left),
                right: Box::new(right),
            };
        }

        Ok(left)
    }

    fn parse_equality(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_comparison()?;

        loop {
            let op = if self.match_kind(&TokenKind::Equal) {
                BinOp::Equal
            } else if self.match_kind(&TokenKind::NotEqual) {
                BinOp::NotEqual
            } else {
                break;
            };

            let right = self.parse_comparison()?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }

        Ok(left)
    }

    fn parse_comparison(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_term()?;

        loop {
            let op = if self.match_kind(&TokenKind::Less) {
                BinOp::Less
            } else if self.match_kind(&TokenKind::Greater) {
                BinOp::Greater
            } else if self.match_kind(&TokenKind::LessEq) {
                BinOp::LessEq
            } else if self.match_kind(&TokenKind::GreaterEq) {
                BinOp::GreaterEq
            } else {
                break;
            };

            let right = self.parse_term()?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }

        Ok(left)
    }

    fn parse_term(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_factor()?;

        loop {
            let op = if self.match_kind(&TokenKind::Plus) {
                BinOp::Add
            } else if self.match_kind(&TokenKind::Minus) {
                BinOp::Sub
            } else {
                break;
            };

            let right = self.parse_factor()?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }

        Ok(left)
    }

    fn parse_factor(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_unary()?;

        loop {
            let op = if self.match_kind(&TokenKind::Star) {
                BinOp::Mul
            } else if self.match_kind(&TokenKind::Slash) {
                BinOp::Div
            } else if self.match_kind(&TokenKind::Div) {
                BinOp::IntDiv
            } else if self.match_kind(&TokenKind::Mod) {
                BinOp::Mod
            } else {
                break;
            };

            let right = self.parse_unary()?;
            left = Expr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            };
        }

        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Expr, String> {
        if self.match_kind(&TokenKind::Minus) {
            let expr = self.parse_unary()?;
            return Ok(Expr::Unary {
                op: UnOp::Neg,
                expr: Box::new(expr),
            });
        }
        if self.match_kind(&TokenKind::Plus) {
            let expr = self.parse_unary()?;
            return Ok(Expr::Unary {
                op: UnOp::Pos,
                expr: Box::new(expr),
            });
        }
        if self.match_kind(&TokenKind::Ne) {
            let expr = self.parse_unary()?;
            return Ok(Expr::Unary {
                op: UnOp::Not,
                expr: Box::new(expr),
            });
        }

        self.parse_power()
    }

    fn parse_power(&mut self) -> Result<Expr, String> {
        let left = self.parse_postfix()?;
        if self.match_kind(&TokenKind::Power) {
            // Right-associative: 2 ** 3 ** 2 == 512, -2 ** 2 == -(2 ** 2)
            let right = self.parse_unary()?;
            return Ok(Expr::Binary {
                op: BinOp::Pow,
                left: Box::new(left),
                right: Box::new(right),
            });
        }
        Ok(left)
    }

    fn parse_postfix(&mut self) -> Result<Expr, String> {
        let mut expr = self.parse_primary()?;

        while self.match_kind(&TokenKind::LBracket) {
            // Could be slice s[a:b], s[:b], s[a:], s[:], or indexing a[i] / a[i, j]
            if self.match_kind(&TokenKind::Colon) {
                let end = if self.peek_kind() == &TokenKind::RBracket {
                    None
                } else {
                    Some(Box::new(self.parse_expr()?))
                };
                self.expect(TokenKind::RBracket, "Ожидалась закрывающая скобка ']'")?;
                expr = Expr::Slice {
                    target: Box::new(expr),
                    start: None,
                    end,
                };
                continue;
            }

            let first = self.parse_expr()?;
            if self.match_kind(&TokenKind::Colon) {
                let end = if self.peek_kind() == &TokenKind::RBracket {
                    None
                } else {
                    Some(Box::new(self.parse_expr()?))
                };
                self.expect(TokenKind::RBracket, "Ожидалась закрывающая скобка ']'")?;
                expr = Expr::Slice {
                    target: Box::new(expr),
                    start: Some(Box::new(first)),
                    end,
                };
            } else {
                let mut indices = vec![first];
                while self.match_kind(&TokenKind::Comma) {
                    indices.push(self.parse_expr()?);
                }
                self.expect(TokenKind::RBracket, "Ожидалась закрывающая скобка ']'")?;
                expr = Expr::Index {
                    target: Box::new(expr),
                    indices,
                };
            }
        }

        Ok(expr)
    }

    fn parse_primary(&mut self) -> Result<Expr, String> {
        let tok = self.peek().clone();

        match tok.kind {
            TokenKind::IntNumber(n) => {
                self.advance();
                Ok(Expr::Int(n))
            }
            TokenKind::FloatNumber(f) => {
                self.advance();
                Ok(Expr::Float(f))
            }
            TokenKind::CharLit(c) => {
                self.advance();
                Ok(Expr::Char(c))
            }
            TokenKind::StringLit(s) => {
                self.advance();
                Ok(Expr::String(s))
            }
            TokenKind::Da => {
                self.advance();
                Ok(Expr::Bool(true))
            }
            TokenKind::Net => {
                self.advance();
                Ok(Expr::Bool(false))
            }
            TokenKind::Znach => {
                self.advance();
                Ok(Expr::Var("знач".to_string()))
            }
            TokenKind::Temperatura => {
                self.advance();
                Ok(Expr::RobotTemperature)
            }
            TokenKind::Radiaciya => {
                self.advance();
                Ok(Expr::RobotRadiation)
            }
            TokenKind::LParen => {
                self.advance();
                let expr = self.parse_expr()?;
                self.expect(TokenKind::RParen, "Ожидалась закрывающая скобка ')'")?;
                Ok(expr)
            }
            // Built-in keyword function forms: int(x), div(a,b), mod(a,b), float(x), str(x)
            TokenKind::Cel | TokenKind::Div | TokenKind::Mod | TokenKind::Veshch | TokenKind::Lit
                if self.peek_next_kind() == Some(&TokenKind::LParen) =>
            {
                let fn_name = match tok.kind {
                    TokenKind::Cel => "int",
                    TokenKind::Div => "div",
                    TokenKind::Mod => "mod",
                    TokenKind::Veshch => "float",
                    TokenKind::Lit => "str",
                    _ => unreachable!(),
                }
                .to_string();
                self.advance(); // consume keyword
                self.advance(); // consume '('
                let args = self.parse_arg_list()?;
                Ok(Expr::FnCall { name: fn_name, args })
            }
            // Robot sensor condition patterns:
            // left/right/up/down free/wall
            TokenKind::Sleva | TokenKind::Sprava | TokenKind::Sverhu | TokenKind::Snizu => {
                self.advance();
                let dir = match tok.kind {
                    TokenKind::Sleva => Direction::Left,
                    TokenKind::Sprava => Direction::Right,
                    TokenKind::Sverhu => Direction::Up,
                    TokenKind::Snizu => Direction::Down,
                    _ => unreachable!(),
                };

                let next = self.peek().clone();
                match next.kind {
                    TokenKind::Svobodno => {
                        self.advance();
                        Ok(Expr::RobotWallCheck { dir, expect_wall: false })
                    }
                    TokenKind::Stena => {
                        self.advance();
                        Ok(Expr::RobotWallCheck { dir, expect_wall: true })
                    }
                    _ => Err(format!(
                        "Ошибка на строке {}: после направления ожидалось 'свободно' или 'стена'",
                        tok.line
                    )),
                }
            }
            // cell is painted / cell is clean
            TokenKind::Kletka => {
                self.advance();
                let next = self.peek().clone();
                match next.kind {
                    TokenKind::Zakrashena => {
                        self.advance();
                        Ok(Expr::RobotPaintedCheck { expect_painted: true })
                    }
                    TokenKind::Chistaya => {
                        self.advance();
                        Ok(Expr::RobotPaintedCheck { expect_painted: false })
                    }
                    _ => Err(format!(
                        "Ошибка на строке {}: после 'клетка' ожидалось 'закрашена' или 'чистая'",
                        tok.line
                    )),
                }
            }
            TokenKind::Ident(_) => {
                let name = self.parse_ident_phrase("Ожидался идентификатор")?;
                if self.match_kind(&TokenKind::LParen) {
                    let args = self.parse_arg_list()?;
                    Ok(Expr::FnCall { name, args })
                } else {
                    Ok(Expr::Var(name))
                }
            }
            _ => Err(format!("Неожиданное выражение на строке {}: {:?}", tok.line, tok.kind)),
        }
    }
}
