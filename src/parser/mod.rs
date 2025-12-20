//! Simple LL(2) parser backed by Logos

use crate::{
    lexer::tokens::{self, LexerExtras, Token},
    parser::{
        ast::{CompoundPart, Expr, NamespacePath, Statement, VarAccess},
        error::ContextFrame,
    },
};
use ariadne::Report;
use bumpalo::{Bump, collections::Vec};
use logos::Logos;
use std::ops::ControlFlow::{self, *};
use std::{mem, ops::Range};

pub mod ast;
pub mod error;
pub mod expr;
pub mod fstring;
pub mod stmt;
pub mod typ;

pub struct Parser<'a> {
    pub filename: &'a str,
    pub source: &'a str,
    pub lexer: logos::SpannedIter<'a, Token<'a>>,
    pub current: Option<SpannedToken<'a>>,
    pub next: Option<SpannedToken<'a>>,
    pub errors: Vec<'a, Report<'static, (&'a str, Range<usize>)>>,
    pub stack: Vec<'a, ContextFrame>,
    pub arena: &'a Bump,
}

pub type Spanned<T> = (T, Range<usize>);
pub type SpannedToken<'a> = Spanned<Token<'a>>;

impl<'a> Parser<'a> {
    pub fn new(filename: &'a str, source: &'a str, arena: &'a Bump) -> Self {
        let lexer = Token::lexer_with_extras(source, LexerExtras { arena });

        let mut parser = Self {
            filename,
            source,
            lexer: lexer.spanned(),
            current: None,
            next: None,
            errors: Vec::new_in(arena),
            stack: Vec::with_capacity_in(10, arena),
            arena,
        };

        parser.current = parser.fetch_next_token();
        parser.next = parser.fetch_next_token();

        parser
    }

    pub fn parse(
        mut self,
    ) -> Result<Vec<'a, Statement<'a>>, Vec<'a, Report<'static, (&'a str, Range<usize>)>>> {
        let res = self.parse_statements();

        if let Continue(res) = res
            && self.errors.is_empty()
        {
            Ok(res)
        } else {
            Err(self.errors)
        }
    }

    fn fetch_next_token(&mut self) -> Option<SpannedToken<'a>> {
        self.lexer.next().map(|(result, span)| {
            let span = span.start..(span.start + span.len());

            match result {
                Ok(token) => (token, span),
                Err(lex_err) => {
                    self.report_lexical_error(span.clone(), lex_err);
                    (Token::Error, span)
                }
            }
        })
    }

    pub fn peek(&self) -> Option<&SpannedToken<'a>> {
        self.current.as_ref()
    }

    pub fn peek_next(&self) -> Option<&SpannedToken<'a>> {
        self.next.as_ref()
    }

    pub fn advance(&mut self) -> ControlFlow<(), SpannedToken<'a>> {
        let prev = self.current.take();
        self.current = self.next.take();

        // stop lexing once we see ::FString
        // parse_fstring does manual lexing
        if !matches!(
            self.current,
            Some((
                Token::FString | Token::FStringRaw | Token::FStringRawHash,
                _
            ))
        ) {
            self.next = self.fetch_next_token();
        }

        match prev {
            Some(tok) => Continue(tok),
            None => {
                self.report_unexpected_eof();
                Break(())
            }
        }
    }

    pub fn expect(&mut self, expected: Token<'a>) -> ControlFlow<(), SpannedToken<'a>> {
        match self.expect_impl(&expected) {
            Continue(tok) => Continue(tok),
            Break(Some(tok)) => {
                self.report_expected_token(&expected, tok);
                Break(())
            }
            _ => Break(()),
        }
    }

    pub fn expect_impl(
        &mut self,
        expected: &Token<'a>,
    ) -> ControlFlow<Option<SpannedToken<'a>>, SpannedToken<'a>> {
        let tok_opt = self.peek();
        if tok_opt.is_none() {
            self.report_unexpected_eof();
            return Break(None);
        }
        let tok = tok_opt.unwrap();

        if std::mem::discriminant(&tok.0) == std::mem::discriminant(&expected) {
            return self.advance().map_break(|_| None);
        }

        // lex err -> dont complain again, just recover
        if matches!(tok.0, Token::Error) {
            return Break(None);
        }

        // dont eat critical token
        if self.is_critical_token(&tok.0) {
            return Break(Some(tok.clone()));
        }

        // eat garbage
        let tok = self.advance().map_break(|_| None)?;
        Break(Some(tok))
    }

    fn is_critical_token(&self, tok: &Token<'a>) -> bool {
        use Token::*;
        matches!(
            tok,
            CloseBrace | CloseParen | Fn | Struct | Element | Mod | Let | Const | Return
        )
    }

    pub fn expect_ident(&mut self) -> ControlFlow<(), &'a str> {
        self.expect_ident_spanned().map_continue(|tok| tok.0)
    }

    pub fn expect_ident_spanned(&mut self) -> ControlFlow<(), Spanned<&'a str>> {
        let tok = self.advance()?;

        match tok.0 {
            Token::Ident(name) => Continue((name, tok.1)),
            _ => {
                self.report_expected_ident(tok);
                Break(())
            }
        }
    }

    /// If current token matches -> consume it
    pub fn eat(&mut self, expected: Token<'a>) -> bool {
        if let Some(tok) = self.peek() {
            if mem::discriminant(&tok.0) == mem::discriminant(&expected) {
                // advance wont fail because peek() was Some
                let _ = self.advance();
                return true;
            }
        }
        false
    }

    /// Parse comma-separated list of expressions until ')'
    pub fn parse_exprs(&mut self) -> ControlFlow<(), Vec<'a, Expr<'a>>> {
        use Token::*;
        self.parse_exprs_until(CloseParen)
    }

    /// Parse comma-separated list of expressions until end token
    fn parse_exprs_until(&mut self, end: Token<'a>) -> ControlFlow<(), Vec<'a, Expr<'a>>> {
        self.parse_comma_list(end, |p| p.parse_expr(true))
    }

    pub(crate) fn parse_comma_list<T, F>(
        &mut self,
        end: Token<'a>,
        mut parse_item: F,
    ) -> ControlFlow<(), Vec<'a, T>>
    where
        F: FnMut(&mut Self) -> ControlFlow<(), T>,
    {
        let mut items = Vec::new_in(self.arena);

        // empty list
        if self.peek().map(|tok| mem::discriminant(&tok.0)) == Some(mem::discriminant(&end)) {
            return Continue(items);
        }

        loop {
            match parse_item(self) {
                Continue(item) => items.push(item),
                Break(()) => {
                    self.recover_to_comma_or_end(&end);

                    if self.peek().map(|tok| mem::discriminant(&tok.0))
                        == Some(mem::discriminant(&end))
                    {
                        break;
                    }

                    if self.eat(Token::Comma) {
                        // trailing comma
                        if self.peek().map(|tok| mem::discriminant(&tok.0))
                            == Some(mem::discriminant(&end))
                        {
                            break;
                        }
                        continue;
                    }

                    break;
                }
            }

            match self.peek() {
                Some((Token::Comma, _)) => {
                    self.advance(); // FIXME
                    if self.peek().map(|tok| mem::discriminant(&tok.0))
                        == Some(mem::discriminant(&end))
                    {
                        break;
                    }
                }
                _ => break,
            }
        }

        Continue(items)
    }

    /// Ex. `namespace::path.field[index].tuple`
    pub(crate) fn parse_var_access(&mut self) -> ControlFlow<(), Spanned<VarAccess<'a>>> {
        use Token::*;
        let (var, mut span) = self.parse_namespace_path()?;
        let mut tail = Vec::new_in(self.arena);

        loop {
            match self.peek() {
                Some((Period, _)) => {
                    self.advance()?;

                    let tok = self.advance()?;
                    let part = match tok.0 {
                        Ident(field) => CompoundPart::Field(field),
                        Literal(tokens::Literal::Int(idx)) => CompoundPart::Tuple(idx),
                        _ => {
                            self.report_expected_field_or_tuple(tok);
                            return Break(());
                        }
                    };

                    tail.push(part);
                    span.end = tok.1.end;
                }
                Some((OpenBracket, _)) => {
                    self.advance()?;
                    let index = self.parse_expr(true)?;
                    self.expect(CloseBracket)?;
                    tail.push(CompoundPart::Bracket(index));
                }
                _ => break,
            }
        }

        Continue((VarAccess { var, tail }, span))
    }

    /// `Ident (:: Ident)*`
    pub(crate) fn parse_namespace_path(&mut self) -> ControlFlow<(), Spanned<NamespacePath<'a>>> {
        use Token::*;
        let mut parts = Vec::new_in(self.arena);
        let (tok, mut span) = self.expect_ident_spanned()?;
        parts.push(tok);

        while matches!(self.peek(), Some((ColonColon, _))) {
            self.advance(); // FIXME
            let (tok2, span2) = self.expect_ident_spanned()?;
            parts.push(tok2);
            span.end = span2.end;
        }

        let tail = parts.pop().unwrap();
        Continue((NamespacePath { ns: parts, tail }, span))
    }
}
