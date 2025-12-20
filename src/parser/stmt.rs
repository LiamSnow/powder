use crate::lexer::tokens::{Literal, Token};
use crate::parser::{Parser, ast::*, error::ContextKind};
use bumpalo::collections::Vec;
use std::mem;
use std::ops::ControlFlow::{self, *};

impl<'a> Parser<'a> {
    pub fn parse_statements(&mut self) -> ControlFlow<(), Vec<'a, Statement<'a>>> {
        let mut statements = Vec::new_in(self.arena);

        loop {
            match self.peek() {
                Some((Token::CloseBrace, _)) | None => break,
                _ => match self.parse_statement() {
                    Continue(stmt) => statements.push(stmt),
                    Break(()) => self.recover_stmt(),
                },
            }
        }

        Continue(statements)
    }

    fn parse_statement(&mut self) -> ControlFlow<(), Statement<'a>> {
        match self.peek() {
            Some((Token::Mod, _)) => self.parse_mod(),
            Some((Token::Dashboard, _)) => self.parse_dashboard(),
            Some((Token::Element, _)) => self.parse_element_defn(),
            Some((Token::Fn, _)) => self.parse_fn_defn(),
            Some((Token::Struct, _)) => self.parse_struct_defn(),
            Some((Token::Enum, _)) => self.parse_enum_defn(),
            Some((Token::Type, _)) => self.parse_type_defn(),

            Some((Token::Use, _)) => self.parse_use(),
            Some((Token::Const, _)) => self.parse_const(),

            Some((Token::Let, _)) => self.parse_let(),
            Some((Token::If, _)) => self.parse_if(),
            Some((Token::For, _)) => self.parse_for(),
            Some((Token::While, _)) => self.parse_while(),

            Some((Token::TBreak, _)) => self.parse_break(),
            Some((Token::TContinue, _)) => self.parse_continue(),
            Some((Token::Return, _)) => self.parse_return(),

            Some((Token::Ident(_), _)) => self.parse_ident_statement(),

            Some(_) => {
                let tok = self.advance()?;
                self.report_unexpected_top_level(tok);
                Break(())
            }
            None => Break(()),
        }
    }

    fn parse_mod(&mut self) -> ControlFlow<(), Statement<'a>> {
        if !self.in_top_level() {
            let tok = self.advance()?;
            self.report_unexpected_definition(tok);
            return Break(());
        }

        self.expect(Token::Mod)?;
        let name = self.expect_ident()?;

        let (_, start_span) = self.expect(Token::OpenBrace)?;

        let body = self.with_context(ContextKind::Module, start_span, |p| {
            let body = p.parse_statements()?;
            p.expect(Token::CloseBrace)?;
            Continue(body)
        })?;

        Continue(Statement::Module { name, body })
    }

    fn parse_dashboard(&mut self) -> ControlFlow<(), Statement<'a>> {
        if !self.in_top_level() {
            let tok = self.advance()?;
            self.report_unexpected_definition(tok);
            return Break(());
        }

        self.expect(Token::Dashboard)?;

        let name = match self.advance() {
            Continue((Token::Literal(Literal::String(s)), _)) => s,
            Continue(tok) => {
                self.report_dashboard_name_must_be_string(tok.clone());
                return Break(());
            }
            Break(_) => {
                self.report_unexpected_eof();
                return Break(());
            }
        };

        let (_, start_span) = self.expect(Token::OpenBrace)?;

        let body = self.with_context(ContextKind::ElementDef, start_span, |p| {
            let body = p.parse_statements()?;
            p.expect(Token::CloseBrace)?;
            Continue(body)
        })?;

        Continue(Statement::DashboardDefn { name, body })
    }

    fn parse_element_defn(&mut self) -> ControlFlow<(), Statement<'a>> {
        if !self.in_top_level() {
            let tok = self.advance()?;
            self.report_unexpected_definition(tok);
            return Break(());
        }

        self.expect(Token::Element)?;
        let name = self.expect_ident()?;

        let params = if matches!(self.peek(), Some((Token::OpenParen, _))) {
            self.parse_parameter_defns()?
        } else {
            Vec::new_in(self.arena)
        };

        let (_, start_span) = self.expect(Token::OpenBrace)?;

        let body = self.with_context(ContextKind::ElementDef, start_span, |p| {
            let body = p.parse_statements()?;
            p.expect(Token::CloseBrace)?;
            Continue(body)
        })?;

        Continue(Statement::ElementDefn { name, params, body })
    }

    fn parse_fn_defn(&mut self) -> ControlFlow<(), Statement<'a>> {
        if !self.in_top_level() {
            let tok = self.advance()?;
            self.report_unexpected_definition(tok);
            return Break(());
        }

        self.expect(Token::Fn)?;
        let name = self.expect_ident()?;
        let params = self.parse_parameter_defns()?;

        let return_type = if self.eat(Token::RArrow) {
            Some(self.parse_type()?)
        } else {
            None
        };

        let (_, start_span) = self.expect(Token::OpenBrace)?;

        let body = self.with_context(ContextKind::FunctionDef, start_span, |p| {
            let body = p.parse_statements()?;
            p.expect(Token::CloseBrace)?;
            Continue(body)
        })?;

        Continue(Statement::FnDefn {
            name,
            params,
            return_type,
            body,
        })
    }

    fn parse_struct_defn(&mut self) -> ControlFlow<(), Statement<'a>> {
        if !self.in_top_level() {
            let tok = self.advance()?;
            self.report_unexpected_definition(tok);
            return Break(());
        }

        self.expect(Token::Struct)?;
        let name = self.expect_ident()?;

        let fields = self.parse_field_defns()?;

        Continue(Statement::StructDefn { name, fields })
    }

    fn parse_enum_defn(&mut self) -> ControlFlow<(), Statement<'a>> {
        if !self.in_top_level() {
            let tok = self.advance()?;
            self.report_unexpected_definition(tok);
            return Break(());
        }

        self.expect(Token::Enum)?;
        let name = self.expect_ident()?;

        let (_, start_span) = self.expect(Token::OpenBrace)?;

        let variants = self.with_context(ContextKind::EnumDef, start_span, |p| {
            let variants = match p.parse_comma_list(Token::CloseBrace, |x| x.expect_ident()) {
                Continue(v) => v,
                Break(()) => Vec::new_in(p.arena),
            };

            p.expect(Token::CloseBrace)?;
            Continue(variants)
        })?;

        Continue(Statement::EnumDefn { name, variants })
    }

    fn parse_type_defn(&mut self) -> ControlFlow<(), Statement<'a>> {
        if !self.in_top_level() {
            let tok = self.advance()?;
            self.report_unexpected_definition(tok);
            return Break(());
        }

        self.expect(Token::Type)?;
        let name = self.expect_ident()?;
        self.expect(Token::Eq)?;
        let value = self.parse_type()?;
        self.expect(Token::SemiColon)?;
        Continue(Statement::TypeDefn { name, value })
    }

    fn parse_use(&mut self) -> ControlFlow<(), Statement<'a>> {
        self.expect(Token::Use)?;
        let path = self.parse_namespace_path()?.0;

        let r#as = if self.eat(Token::As) {
            if self.eat(Token::Star) {
                Some("*")
            } else {
                Some(self.expect_ident()?)
            }
        } else {
            None
        };

        self.expect(Token::SemiColon)?;
        Continue(Statement::Use { path, r#as })
    }

    fn parse_const(&mut self) -> ControlFlow<(), Statement<'a>> {
        self.expect(Token::Const)?;
        let name = self.expect_ident()?;
        self.expect(Token::Colon)?;
        let r#type = self.parse_type()?;
        self.expect(Token::Eq)?;
        let value = self.parse_expr_errable(true);
        self.expect(Token::SemiColon)?;

        Continue(Statement::Const {
            name,
            r#type,
            value,
        })
    }

    fn parse_let(&mut self) -> ControlFlow<(), Statement<'a>> {
        if !self.in_function_or_element() {
            let tok = self.advance()?;
            self.report_unexpected_logic(tok);
            return Break(());
        }

        self.expect(Token::Let)?;
        let (mut name, span) = self.expect_ident_spanned()?;

        if name == "mut" {
            self.report_mut(span);
            // just skip it
            if let Some((Token::Ident(_), _)) = self.peek() {
                name = self.expect_ident()?;
            }
        }

        let r#type = if self.eat(Token::Colon) {
            Some(self.parse_type()?)
        } else {
            None
        };

        self.expect(Token::Eq)?;
        let value = self.parse_expr_errable(true);
        self.expect(Token::SemiColon)?;

        Continue(Statement::Let {
            name,
            r#type,
            value,
        })
    }

    fn parse_if(&mut self) -> ControlFlow<(), Statement<'a>> {
        if !self.in_function_or_element() {
            let tok = self.advance()?;
            self.report_unexpected_logic(tok);
            return Break(());
        }

        self.expect(Token::If)?;
        let cond = self.parse_expr_errable(false);
        let body = self.parse_block()?;
        let r#else = self.parse_else_chain()?;
        Continue(Statement::If { cond, body, r#else })
    }

    fn parse_for(&mut self) -> ControlFlow<(), Statement<'a>> {
        if !self.in_function_or_element() {
            let tok = self.advance()?;
            self.report_unexpected_logic(tok);
            return Break(());
        }

        self.expect(Token::For)?;
        let var = self.expect_ident()?;
        self.expect(Token::In)?;
        let iter = self.parse_expr_errable(false);

        let (_, start_span) = self.expect(Token::OpenBrace)?;

        let body = self.with_context(ContextKind::Loop, start_span, |p| {
            let body = p.parse_statements()?;
            p.expect(Token::CloseBrace)?;
            Continue(body)
        })?;

        Continue(Statement::For { var, iter, body })
    }

    fn parse_while(&mut self) -> ControlFlow<(), Statement<'a>> {
        if !self.in_function_or_element() {
            let tok = self.advance()?;
            self.report_unexpected_logic(tok);
            return Break(());
        }

        self.expect(Token::While)?;
        let cond = self.parse_expr_errable(false);

        let (_, start_span) = self.expect(Token::OpenBrace)?;

        let body = self.with_context(ContextKind::Loop, start_span, |p| {
            let body = p.parse_statements()?;
            p.expect(Token::CloseBrace)?;
            Continue(body)
        })?;

        Continue(Statement::While { cond, body })
    }

    fn parse_break(&mut self) -> ControlFlow<(), Statement<'a>> {
        if !self.in_loop() {
            let tok = self.advance()?;
            self.report_loop_control_outside_loop(tok);
            return Break(());
        }

        self.expect(Token::TBreak)?;
        self.expect(Token::SemiColon)?;
        Continue(Statement::Break)
    }

    fn parse_continue(&mut self) -> ControlFlow<(), Statement<'a>> {
        if !self.in_loop() {
            let tok = self.advance()?;
            self.report_loop_control_outside_loop(tok);
            return Break(());
        }

        self.expect(Token::TContinue)?;
        self.expect(Token::SemiColon)?;
        Continue(Statement::Continue)
    }

    fn parse_return(&mut self) -> ControlFlow<(), Statement<'a>> {
        if !self.in_function() {
            let tok = self.advance()?;
            self.report_return_outside_function(tok);
            return Break(());
        }

        self.expect(Token::Return)?;

        let value = if matches!(self.peek(), Some((Token::SemiColon, _))) {
            None
        } else {
            Some(self.parse_expr(true)?)
        };

        self.expect(Token::SemiColon)?;
        Continue(Statement::Return(value))
    }

    fn parse_ident_statement(&mut self) -> ControlFlow<(), Statement<'a>> {
        if !self.in_function_or_element() {
            let tok = self.advance()?;
            match tok.0 {
                Token::Ident(name) => {
                    self.report_unknown_ident_statement(name, tok.1);
                }
                _ => {
                    self.report_unexpected_top_level(tok);
                }
            }
            return Break(());
        }

        let var = self.parse_var_access()?;

        use Token::*;
        match self.peek() {
            Some((Eq, _)) => self.parse_assign(var.0),
            Some((
                PlusEq | MinusEq | StarEq | SlashEq | PercentEq | StarStarEq | CaretEq | AndEq
                | OrEq | ShlEq | ShrEq,
                _,
            )) => self.parse_compound_assign(var.0),
            Some((OpenParen, _)) | Some((OpenBrace, _)) => {
                self.parse_fn_call_or_element_inst(var.0)
            }
            Some(_) => {
                self.report_unknown_ident_statement(var.0.var.tail, var.1);
                Break(())
            }
            None => {
                let tok = self.advance()?;
                self.report_expected_statement_continuation(tok);
                Break(())
            }
        }
    }

    fn parse_assign(&mut self, var: VarAccess<'a>) -> ControlFlow<(), Statement<'a>> {
        self.expect(Token::Eq)?;
        let value = self.parse_expr_errable(true);
        self.expect(Token::SemiColon)?;
        Continue(Statement::Assign { var, value })
    }

    fn parse_compound_assign(&mut self, var: VarAccess<'a>) -> ControlFlow<(), Statement<'a>> {
        use Token::*;
        let (op_tok, _) = self.advance()?;
        let op = match op_tok {
            PlusEq => Opcode::Add,
            MinusEq => Opcode::Sub,
            StarEq => Opcode::Mul,
            SlashEq => Opcode::Div,
            PercentEq => Opcode::Mod,
            StarStarEq => Opcode::Pow,
            CaretEq => Opcode::Xor,
            AndEq => Opcode::And,
            OrEq => Opcode::Or,
            ShlEq => Opcode::Shl,
            ShrEq => Opcode::Shr,
            _ => unreachable!(),
        };

        let value = self.parse_expr_errable(true);
        self.expect(Token::SemiColon)?;
        Continue(Statement::CompoundAssign { var, op, value })
    }

    /// Start parsing and figure out what it is after
    /// If we counter named parameter (`(size: large)`) its an element
    /// Or if we see a body '{' after, its an element
    /// Or if we are already inside an element, assume it always an element
    fn parse_fn_call_or_element_inst(
        &mut self,
        var: VarAccess<'a>,
    ) -> ControlFlow<(), Statement<'a>> {
        let params = if matches!(self.peek(), Some((Token::OpenParen, _))) {
            let (_, start_span) = self.expect(Token::OpenParen)?;

            self.with_context(ContextKind::FnCall, start_span, |p| {
                let params = p.parse_comma_list(Token::CloseParen, |x| x.parse_named_param())?;
                p.expect(Token::CloseParen)?;
                Continue(params)
            })?
        } else {
            Vec::new_in(self.arena)
        };

        let in_element = self.in_element();
        let has_named = params.iter().any(|p| p.name.is_some());
        let has_body = matches!(self.peek(), Some((Token::OpenBrace, _)));

        if in_element || has_body || has_named {
            let name = var.var.tail;

            let body = if has_body {
                let (_, start_span) = self.expect(Token::OpenBrace)?;
                self.with_context(ContextKind::ElementDef, start_span, |p| {
                    let body = p.parse_statements()?;
                    p.expect(Token::CloseBrace)?;
                    Continue(body)
                })?
            } else {
                Vec::new_in(self.arena)
            };

            Continue(Statement::ElementInst { name, params, body })
        } else {
            let mut exprs = Vec::new_in(self.arena);
            for param in params {
                exprs.push(param.value);
            }

            self.expect(Token::SemiColon)?;
            Continue(Statement::FnCall {
                name: var,
                params: exprs,
            })
        }
    }

    fn parse_parameter_defn(&mut self) -> ControlFlow<(), ParameterDefn<'a>> {
        let (name, span) = self.expect_ident_spanned()?;

        match self.expect_impl(&Token::Colon) {
            Continue(_) => {}
            Break(Some(found)) => {
                self.report_missing_type_separator(name, span, found);
                return Break(());
            }
            Break(None) => return Break(()),
        }

        let r#type = self.parse_type()?;
        Continue(ParameterDefn { name, r#type })
    }

    fn parse_parameter_defns(&mut self) -> ControlFlow<(), Vec<'a, ParameterDefn<'a>>> {
        let (_, start_span) = self.expect(Token::OpenParen)?;

        self.with_context(ContextKind::FunctionParams, start_span, |p| {
            let params = match p.parse_comma_list(Token::CloseParen, |x| x.parse_parameter_defn()) {
                Continue(param_list) => param_list,
                Break(()) => Vec::new_in(p.arena),
            };

            p.expect(Token::CloseParen)?;
            Continue(params)
        })
    }

    fn parse_field_defn(&mut self) -> ControlFlow<(), FieldDefn<'a>> {
        let (name, span) = self.expect_ident_spanned()?;

        match self.expect_impl(&Token::Colon) {
            Continue(_) => {}
            Break(Some(found)) => {
                self.report_missing_type_separator(name, span, found);
                return Break(());
            }
            Break(None) => return Break(()),
        }

        let r#type = self.parse_type()?;
        Continue(FieldDefn { name, r#type })
    }

    fn parse_field_defns(&mut self) -> ControlFlow<(), Vec<'a, FieldDefn<'a>>> {
        let (_, start_span) = self.expect(Token::OpenBrace)?;

        self.with_context(ContextKind::StructDef, start_span, |p| {
            let fields = match p.parse_comma_list(Token::CloseBrace, |x| x.parse_field_defn()) {
                Continue(f) => f,
                Break(()) => Vec::new_in(p.arena),
            };

            p.expect(Token::CloseBrace)?;
            Continue(fields)
        })
    }

    fn parse_block(&mut self) -> ControlFlow<(), Vec<'a, Statement<'a>>> {
        let (_, start_span) = self.expect(Token::OpenBrace)?;

        self.with_context(ContextKind::Block, start_span, |p| {
            let stmts = match p.parse_statements() {
                Continue(s) => s,
                Break(()) => Vec::new_in(p.arena),
            };

            p.expect(Token::CloseBrace)?;
            Continue(stmts)
        })
    }

    fn parse_else_chain(&mut self) -> ControlFlow<(), Option<&'a Else<'a>>> {
        let is_elseif = match self.eat(Token::Else) {
            true => self.eat(Token::If),
            false => match self.peek() {
                Some((Token::Ident("elif"), span)) => {
                    self.report_elif(span.clone());
                    // treat as `else if` to continue parsing
                    true
                }
                _ => {
                    // unexpected token
                    return Continue(None);
                }
            },
        };

        if is_elseif {
            let cond = self.parse_expr_errable(false);
            let body = self.parse_block()?;
            let r#else = self.parse_else_chain()?;

            Continue(Some(self.arena.alloc(Else::If { cond, body, r#else })))
        } else {
            let body = self.parse_block()?;
            Continue(Some(self.arena.alloc(Else::Else(body))))
        }
    }

    fn parse_named_param(&mut self) -> ControlFlow<(), NamedParameterInst<'a>> {
        let is_named = matches!(self.peek(), Some((Token::Ident(_), _)))
            && matches!(self.peek_next(), Some((Token::Colon, _)));

        let name = if is_named {
            let name = match self.advance()?.0 {
                Token::Ident(n) => n,
                _ => unreachable!(),
            };
            self.advance()?;
            Some(name)
        } else {
            None
        };

        let value = self.parse_expr(true)?;
        Continue(NamedParameterInst { name, value })
    }

    fn recover_stmt(&mut self) {
        let mut brace_depth = 0;

        while let Some((tok, _)) = self.peek() {
            match tok {
                Token::SemiColon if brace_depth == 0 => {
                    let _ = self.advance();
                    return;
                }

                Token::OpenBrace => {
                    brace_depth += 1;
                    let _ = self.advance();
                }

                Token::CloseBrace => {
                    if brace_depth > 0 {
                        brace_depth -= 1;
                        let _ = self.advance();
                    } else {
                        return;
                    }
                }

                Token::Fn
                | Token::Struct
                | Token::Element
                | Token::Let
                | Token::Mod
                | Token::Enum
                | Token::Type
                | Token::Const
                    if brace_depth == 0 =>
                {
                    return;
                }

                _ => {
                    let _ = self.advance();
                }
            }
        }
    }

    pub(crate) fn recover_to_comma_or_end(&mut self, end: &Token<'a>) {
        while let Some((tok, _)) = self.peek() {
            if mem::discriminant(tok) == mem::discriminant(end) {
                return;
            }
            if matches!(tok, Token::Comma) {
                return;
            }
            if matches!(
                tok,
                Token::CloseParen | Token::CloseBracket | Token::CloseBrace
            ) {
                return;
            }
            let _ = self.advance();
        }
    }
}
