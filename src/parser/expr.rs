//! Pratt parser
//! https://matklad.github.io/2020/04/13/simple-but-powerful-pratt-parsing.html

use crate::lexer::tokens::{self, Token};
use crate::parser::{Parser, ast::*, error::ContextKind};
use bumpalo::collections::Vec;
use std::ops::ControlFlow::{self, *};

impl<'a> Parser<'a> {
    /// curly = false means struct instantiations must be wrapped in parenthesis
    pub fn parse_expr(&mut self, curly: bool) -> ControlFlow<(), Expr<'a>> {
        self.parse_ternary(curly)
    }

    pub fn parse_expr_errable(&mut self, curly: bool) -> Expr<'a> {
        match self.parse_expr(curly) {
            Continue(e) => e,
            Break(()) => {
                self.recover_expr();
                Expr::Error
            }
        }
    }

    // we failed parsing -> try to get back to a good place to continue parsing
    // (so we can find all errors)
    fn recover_expr(&mut self) {
        let context_closer = self.stack.last().and_then(|f| f.kind.closing_token());

        while let Some((tok, _)) = self.peek() {
            // find end of the current context: '}', ']', or ')'
            if let Some(ref closer) = context_closer {
                if std::mem::discriminant(tok) == std::mem::discriminant(closer) {
                    return;
                }
            }

            match tok {
                // expr closer
                // ex. comma in function call args
                Token::SemiColon | Token::Comma => return,

                // failsafe
                Token::CloseParen | Token::CloseBracket | Token::CloseBrace => return,

                // next statement started
                // they probs missed a ';'
                Token::Let
                | Token::Const
                | Token::If
                | Token::For
                | Token::While
                | Token::Return
                | Token::TBreak
                | Token::TContinue => return,

                _ => {
                    if self.advance().is_break() {
                        return;
                    }
                }
            }
        }
    }

    /// `cond ? a : b`
    fn parse_ternary(&mut self, curly: bool) -> ControlFlow<(), Expr<'a>> {
        use Token::*;
        let cond = self.parse_range(curly)?;

        if self.eat(Question) {
            // 'a' is delimited by '?' and ':' so we can have curly
            let a = self.parse_expr(true)?;
            self.expect(Colon)?;
            // '{' could be mean b is a struct OR start of block
            // so we have to assume its the block
            let b = self.parse_expr(curly)?;

            Continue(Expr::Ternary {
                cond: self.arena.alloc(cond),
                a: self.arena.alloc(a),
                b: self.arena.alloc(b),
            })
        } else {
            Continue(cond)
        }
    }

    /// `a..b` or `a..=b`
    fn parse_range(&mut self, curly: bool) -> ControlFlow<(), Expr<'a>> {
        use Token::*;
        let lhs = self.parse_binop(0, curly)?;

        match self.peek() {
            Some((DotDot, _)) => {
                self.advance()?;
                let rhs = self.parse_binop(0, curly)?;
                Continue(Expr::Range {
                    min: self.arena.alloc(lhs),
                    max: self.arena.alloc(rhs),
                    inclusive: false,
                })
            }
            Some((DotDotEq, _)) => {
                self.advance()?;
                let rhs = self.parse_binop(0, curly)?;
                Continue(Expr::Range {
                    min: self.arena.alloc(lhs),
                    max: self.arena.alloc(rhs),
                    inclusive: true,
                })
            }
            _ => Continue(lhs),
        }
    }

    fn parse_binop(&mut self, min_bp: u8, curly: bool) -> ControlFlow<(), Expr<'a>> {
        let mut lhs = match self.parse_cast(curly) {
            Continue(e) => e,
            Break(()) => Expr::Error,
        };

        loop {
            // get token + handle foreign gracefully
            let (op_token, is_foreign) = match self.peek() {
                Some((tok, _)) if tok.is_binop() => (tok.clone(), false),
                Some((Token::Ident("and"), _)) => (Token::AndAnd, true),
                Some((Token::Ident("or"), _)) => (Token::OrOr, true),
                Some((Token::Ident("is"), _)) => (Token::EqEq, true),
                _ => break,
            };

            let (l_bp, r_bp) = op_token.binding_power();
            if l_bp < min_bp {
                break;
            }

            let spanned_tok = self.advance()?;

            if is_foreign {
                self.report_foreign_binary_op(spanned_tok);
            }

            let rhs = match self.parse_binop(r_bp, curly) {
                Continue(e) => e,
                Break(()) => Expr::Error,
            };

            lhs = Expr::BinOp(
                self.arena.alloc(lhs),
                op_token.to_opcode(),
                self.arena.alloc(rhs),
            );
        }

        Continue(lhs)
    }

    /// `expr as Type` (left associative)
    fn parse_cast(&mut self, curly: bool) -> ControlFlow<(), Expr<'a>> {
        use Token::*;
        let mut expr = match self.parse_unary(curly) {
            Continue(e) => e,
            Break(()) => Expr::Error,
        };

        while self.eat(As) {
            let to = match self.parse_type() {
                Continue(t) => t,
                Break(()) => break,
            };

            expr = Expr::Cast {
                value: self.arena.alloc(expr),
                to,
            };
        }

        Continue(expr)
    }

    /// `!expr` or `-expr`
    fn parse_unary(&mut self, curly: bool) -> ControlFlow<(), Expr<'a>> {
        use Token::*;
        match self.peek() {
            Some((Bang, _)) => {
                self.advance()?;
                let expr = match self.parse_unary(curly) {
                    Continue(e) => e,
                    Break(()) => Expr::Error,
                };
                Continue(Expr::LogicalNot(self.arena.alloc(expr)))
            }
            Some((Minus, _)) => {
                self.advance()?;
                let expr = match self.parse_unary(curly) {
                    Continue(e) => e,
                    Break(()) => Expr::Error,
                };
                Continue(Expr::Neg(self.arena.alloc(expr)))
            }
            Some((Ident("not"), _)) => {
                let tok = self.advance()?;
                self.report_foreign_unary_op(tok);

                // handle gracefully
                let expr = match self.parse_unary(curly) {
                    Continue(e) => e,
                    Break(()) => Expr::Error,
                };
                Continue(Expr::LogicalNot(self.arena.alloc(expr)))
            }
            _ => self.parse_atom(curly),
        }
    }

    fn parse_atom(&mut self, curly: bool) -> ControlFlow<(), Expr<'a>> {
        use Token::*;

        // skip lexical errors
        // TODO FIXME this is not right lol
        if matches!(self.peek(), Some((Token::Error, _))) {
            while matches!(self.peek(), Some((Token::Error, _))) {
                self.advance()?;
            }
            return Continue(Expr::Error);
        }

        if let Some((Ident("new"), _)) = self.peek() {
            let tok = self.advance()?;
            self.report_foreign_new(tok);
            // just skip it
            return self.parse_atom(curly);
        }

        let tok_opt = self.peek();
        if tok_opt.is_none() {
            self.report_unexpected_eof();
            return Break(());
        }

        let tok = tok_opt.unwrap().clone();

        match tok.0 {
            Ident("True") | Ident("False") => {
                let tok = self.advance()?;
                self.report_capitalized_bool(tok.clone());
                let val = matches!(tok.0, Token::Ident("True"));
                Continue(Expr::Literal(tokens::Literal::Bool(val)))
            }

            Literal(_) => self.parse_literal(),
            Ident(_) => self.parse_ident_expr(curly),
            OpenBracket => self.parse_list(),
            OpenParen => self.parse_paren_or_tuple(),

            FString => self.parse_fstring(),
            FStringRaw => self.parse_raw_fstring(),
            FStringRawHash => self.parse_raw_hash_fstring(),

            // delimiter missing expression (ex. `let a = ;`)
            // dont consume, leave for stmt.rs to error out on
            SemiColon | CloseParen | CloseBracket | CloseBrace | Comma => {
                self.report_expected_expression(tok);
                Continue(Expr::Error)
            }

            // unexpected token
            // ex. `10 + + 2` we get the 2nd '+'
            _ => {
                let bad_token = self.advance()?;
                self.report_expected_expression(bad_token);

                // eat everything after to prevent error spam
                while let Some((next, _)) = self.peek() {
                    match next {
                        SemiColon | CloseParen | CloseBracket | CloseBrace | Comma | Gt => break,
                        _ => {
                            self.advance()?;
                        }
                    }
                }

                Continue(Expr::Error)
            }
        }
    }

    fn parse_literal(&mut self) -> ControlFlow<(), Expr<'a>> {
        match self.advance()?.0 {
            Token::Literal(lit) => Continue(Expr::Literal(lit)),
            _ => unreachable!(),
        }
    }

    fn parse_ident_expr(&mut self, curly: bool) -> ControlFlow<(), Expr<'a>> {
        use Token::*;
        let var = self.parse_var_access()?.0;

        match self.peek() {
            Some((OpenParen, _)) => self.parse_fn_call_expr(var),
            // only allow struct parsing if curly=true
            // otherwise we could accidentally consume the block after a 'if' or loop
            Some((OpenBrace, _)) if curly => self.parse_struct_inst(var),
            _ => Continue(Expr::Var(var)),
        }
    }

    /// `<VarAccess> ( <Expr>,* )`
    fn parse_fn_call_expr(&mut self, name: VarAccess<'a>) -> ControlFlow<(), Expr<'a>> {
        let (_, start_span) = self.expect(Token::OpenParen)?;

        let params = self.with_context(ContextKind::FnCall, start_span, |p| {
            // delimeted by ')' so we can safely parse structs
            let params = p.parse_exprs()?;
            p.expect(Token::CloseParen)?;
            Continue(params)
        })?;

        Continue(Expr::FnCall { name, params })
    }

    /// `Name { field: value, ... }`
    fn parse_struct_inst(&mut self, var: VarAccess<'a>) -> ControlFlow<(), Expr<'a>> {
        let name = var.var;

        let (_, start_span) = self.expect(Token::OpenBrace)?;

        let fields = self.with_context(ContextKind::StructInst, start_span, |p| {
            let fields = p.parse_comma_list(Token::CloseBrace, |x| x.parse_field_inst())?;
            p.expect(Token::CloseBrace)?;
            Continue(fields)
        })?;

        Continue(Expr::Compound(Compound::Struct { name, fields }))
    }

    /// `name: expr` or just `name` (shorthand)
    fn parse_field_inst(&mut self) -> ControlFlow<(), FieldInst<'a>> {
        use Token::*;
        let name = self.expect_ident()?;

        if self.eat(Colon) {
            // struct values delimited by ',' or '}'
            // so internal structs are safe
            let value = self.parse_expr(true)?;
            Continue(FieldInst {
                name,
                value: Some(value),
            })
        } else {
            Continue(FieldInst { name, value: None })
        }
    }

    /// `[ expr, expr, ... ]`
    fn parse_list(&mut self) -> ControlFlow<(), Expr<'a>> {
        use Token::*;

        let (_, start_span) = self.expect(OpenBracket)?;

        let items = self.with_context(ContextKind::List, start_span, |p| {
            // list delimited ']' so structs are safe
            let items = p.parse_exprs_until(CloseBracket)?;
            p.expect(CloseBracket)?;
            Continue(items)
        })?;

        Continue(Expr::Compound(Compound::List(items)))
    }

    fn parse_paren_or_tuple(&mut self) -> ControlFlow<(), Expr<'a>> {
        use Token::*;

        let (_, start_span) = self.expect(OpenParen)?;

        self.with_context(ContextKind::ParenExpr, start_span, |p| {
            // empty tuple `()`
            if p.eat(CloseParen) {
                return Continue(Expr::Compound(Compound::Tuple(Vec::new_in(p.arena))));
            }

            // delimeted by ')' so structs are safe
            let first = p.parse_expr(true)?;

            match p.peek() {
                Some((CloseParen, _)) => {
                    // `(expr)`
                    // treat as just expr (1-element tuples not allowed)
                    p.advance()?;
                    Continue(first)
                }
                Some((Comma, _)) => {
                    p.advance()?;

                    // `(expr,)`
                    // treat as just expr (1-element tuples not allowed)
                    if p.eat(CloseParen) {
                        return Continue(first);
                    }

                    // 2+ element tuple
                    let mut items = Vec::new_in(p.arena);
                    items.push(first);

                    loop {
                        items.push(p.parse_expr(true)?);

                        match p.peek() {
                            Some((Comma, _)) => {
                                p.advance()?;
                                if matches!(p.peek(), Some((CloseParen, _))) {
                                    break;
                                }
                            }
                            Some((CloseParen, _)) => break,
                            _ => {
                                let tok = p.advance()?;
                                p.report_expected_token(&CloseParen, tok);
                                return Break(());
                            }
                        }
                    }

                    p.expect(CloseParen)?;
                    Continue(Expr::Compound(Compound::Tuple(items)))
                }
                _ => {
                    let tok = p.advance()?;
                    p.report_expected_token(&CloseParen, tok);
                    Break(())
                }
            }
        })
    }
}

impl<'a> Token<'a> {
    fn is_binop(&self) -> bool {
        use Token::*;
        matches!(
            self,
            Plus | Minus
                | Star
                | Slash
                | Percent
                | StarStar
                | EqEq
                | Neq
                | Lt
                | Le
                | Gt
                | Ge
                | AndAnd
                | OrOr
                | And
                | Or
                | Caret
                | Shl
                | Shr
        )
    }

    fn binding_power(&self) -> (u8, u8) {
        use Token::*;
        match self {
            OrOr => (3, 4),
            AndAnd => (5, 6),
            EqEq | Neq | Lt | Le | Gt | Ge => (7, 8),
            Or => (9, 10),
            Caret => (11, 12),
            And => (13, 14),
            Shl | Shr => (15, 16),
            Plus | Minus => (17, 18),
            Star | Slash | Percent => (19, 20),
            StarStar => (22, 21),
            _ => (0, 0),
        }
    }

    fn to_opcode(&self) -> Opcode {
        use Token::*;
        match self {
            Plus => Opcode::Add,
            Minus => Opcode::Sub,
            Star => Opcode::Mul,
            Slash => Opcode::Div,
            Percent => Opcode::Mod,
            StarStar => Opcode::Pow,
            EqEq => Opcode::EqEq,
            Neq => Opcode::Neq,
            Lt => Opcode::Lt,
            Le => Opcode::Le,
            Gt => Opcode::Gt,
            Ge => Opcode::Ge,
            AndAnd => Opcode::AndAnd,
            OrOr => Opcode::OrOr,
            And => Opcode::And,
            Or => Opcode::Or,
            Caret => Opcode::Xor,
            Shl => Opcode::Shl,
            Shr => Opcode::Shr,
            _ => unreachable!("Not a binary operator"),
        }
    }
}
