use crate::{
    lexer::tokens::Token,
    parser::{Parser, ast::*, error::ContextKind},
};
use bumpalo::collections::Vec;
use std::ops::ControlFlow::{self, *};

impl<'a> Parser<'a> {
    pub fn parse_type(&mut self) -> ControlFlow<(), Type<'a>> {
        match self.peek() {
            Some((Token::OpenParen, _)) => self.parse_tuple(),
            _ => self.parse_base_with_postfix(),
        }
    }

    /// base + list postfix `[]`
    fn parse_base_with_postfix(&mut self) -> ControlFlow<(), Type<'a>> {
        let mut ty = self.parse_base()?;

        while let Some((Token::OpenBracket, _)) = self.peek() {
            let (_, span) = self.advance()?;

            // TODO can be much simpler without context
            // just look for current '[' + next ']'
            self.with_context(ContextKind::List, span, |p| {
                p.expect(Token::CloseBracket)?;
                Continue(())
            })?;

            ty = Type::List(self.arena.alloc(ty));
        }

        Continue(ty)
    }

    fn parse_base(&mut self) -> ControlFlow<(), Type<'a>> {
        let tok_pair = self.peek();
        if tok_pair.is_none() {
            self.report_unexpected_eof();
            return Break(());
        }
        let (tok, _) = tok_pair.unwrap();

        match tok {
            Token::IntType => {
                self.advance()?;
                Continue(Type::Int)
            }
            Token::FloatType => {
                self.advance()?;
                Continue(Type::Float)
            }
            Token::BoolType => {
                self.advance()?;
                Continue(Type::Bool)
            }
            Token::StringType => {
                self.advance()?;
                Continue(Type::String)
            }
            Token::Ident(_) => {
                if let (Token::Ident(name), _) = self.advance()? {
                    Continue(Type::Custom(name))
                } else {
                    unreachable!()
                }
            }
            _ => {
                let bad_token = tok_pair.unwrap().clone();
                self.report_expected_type(bad_token);
                self.advance()?;
                Break(())
            }
        }
    }

    fn parse_tuple(&mut self) -> ControlFlow<(), Type<'a>> {
        let (_, start_span) = self.expect(Token::OpenParen)?;

        self.with_context(ContextKind::Tuple, start_span, |p| {
            // empty tuple `()`
            if p.eat(Token::CloseParen) {
                return Continue(Type::Tuple(Vec::new_in(p.arena)));
            }

            let first = p.parse_type()?;

            // `(Type)` -> `Type`
            // 1-element tuples aren't supported because we cant
            // distinguish them in expressions between just a group
            if p.eat(Token::CloseParen) {
                return Continue(first);
            }

            if p.eat(Token::Comma) {
                // `(Type,)`
                if p.eat(Token::CloseParen) {
                    return Continue(first);
                }
            } else if let Some(bad_token) = p.peek().cloned() {
                p.report_expected_token(&Token::CloseParen, bad_token);
                p.advance()?;
                return Break(());
            } else {
                p.report_unexpected_eof();
                return Break(());
            }

            // 2+ elemnent tuple
            let mut types = Vec::new_in(p.arena);
            types.push(first);

            loop {
                types.push(p.parse_type()?);

                match p.peek() {
                    Some((Token::Comma, _)) => {
                        p.advance()?;
                        if matches!(p.peek(), Some((Token::CloseParen, _))) {
                            break;
                        }
                    }
                    Some((Token::CloseParen, _)) => break,
                    Some(bad_token) => {
                        let bad_token = bad_token.clone();
                        p.report_expected_token(&Token::CloseParen, bad_token);
                        p.advance()?;
                        return Break(());
                    }
                    None => {
                        p.report_unexpected_eof();
                        return Break(());
                    }
                }
            }

            p.expect(Token::CloseParen)?;
            Continue(Type::Tuple(types))
        })
    }
}
