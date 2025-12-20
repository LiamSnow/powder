//! Feature complete Python F-Strings, except for [#unsupported_features] and [#extra_features]
//!
//! The F-String is made up of two core parts:
//!  1. *Strings*: The normal string parse
//!      - handled just like string::parse_string()
//!  2. *Interpolations* (Replacement Fields)
//!
//! # Interpolation Syntax
//! ::= `"{" <Expr> (":" <Format>)? "}"`
//!
//! `Expr`: Any expression, ex `1+2`
//!
//! `Format`: See [FStringFormat]
//!
//!
//! # Unsupported Features
//!  - Conversion flags (`!r`, `!s`, `!a`)
//!  - Datetime formatting
//!  - Replacements in format section
//!  - Python 3.8 `=` flat (expression printing)
//!  - Comments in interpolations
//!  - Any colon `:`, except for in ternaries (types in `let` declarations, struct instantiation, any definitions)
//!
//! # Extra Features
//!  - Escape sequences in interpolation blocks
//!

use crate::lexer::string::{StringParser, check_closing_hashes};
use crate::lexer::tokens::{LexerExtras, Token};
use crate::parser::{Parser, ast::*};
use bumpalo::collections::Vec;
use derive_more::Display;
use logos::Logos;
use std::mem;
use std::ops::ControlFlow::{self, *};

/// Struct is outlined in order of format spec. All fields optional.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct FStringFormat {
    /// defaults to space
    pub fill_char: Option<char>,
    pub align: Option<Align>,
    pub sign: Sign,
    /// `#`
    /// adds prefixes (`0b`, `0x`, `0X`) for binary/hex/octal
    /// guarantees a decimal point for floats
    pub alt_form: bool,
    /// `0`
    /// equiv. to `fill_char=0` + `align=AfterSign`
    pub zero_pad: bool,
    /// minimum total field width
    pub width: Option<u32>,
    /// thousands separator
    pub grouping: Option<Grouping>,
    /// `.<Integer>`
    /// floats: # of digits after decimal place
    /// strings: max # of characters
    pub precision: Option<u32>,
    pub type_spec: Option<TypeSpec>,
}

#[derive(Clone, Copy, Debug, PartialEq, Display)]
pub enum Align {
    /// default for strings
    #[display("<")]
    Left,
    /// default for numbers
    #[display(">")]
    Right,
    #[display("^")]
    Center,
    /// padding after sign, before digits (numbers only)
    #[display("=")]
    AfterSign,
}

#[derive(Clone, Copy, Debug, PartialEq, Default, Display)]
pub enum Sign {
    /// show sign for positive and negative numbers
    #[display("+")]
    Always,
    /// only show sign on negative numbers
    #[default]
    #[display("-")]
    OnlyNegative,
    /// space for positive, minus for negative
    #[display(" ")]
    SpacePositiveMinusNegative,
}

#[derive(Clone, Copy, Debug, PartialEq, Display)]
pub enum Grouping {
    #[display(",")]
    Comma,
    #[display("_")]
    Underscore,
}

#[derive(Clone, Copy, Debug, PartialEq, Display)]
pub enum TypeSpec {
    // string
    #[display("s")]
    String,

    // int
    #[display("b")]
    Binary,
    #[display("c")]
    Character,
    #[display("d")]
    Decimal,
    #[display("o")]
    Octal,
    #[display("x")]
    HexLower,
    #[display("X")]
    HexUpper,

    // float
    #[display("e")]
    ExpLower,
    #[display("E")]
    ExpUpper,
    #[display("f")]
    FixedLower,
    #[display("F")]
    FixedUpper,
    #[display("g")]
    GeneralLower,
    #[display("G")]
    GeneralUpper,
    #[display("%")]
    Percentage,

    // float or int
    #[display("n")]
    Number,
}

impl<'a> Parser<'a> {
    pub fn parse_fstring(&mut self) -> ControlFlow<(), Expr<'a>> {
        let parser = StringParser::default();
        self.parse_fstring_impl(parser, 0)
    }

    pub fn parse_raw_fstring(&mut self) -> ControlFlow<(), Expr<'a>> {
        let parser = StringParser {
            is_raw: true,
            ..Default::default()
        };
        self.parse_fstring_impl(parser, 0)
    }

    pub fn parse_raw_hash_fstring(&mut self) -> ControlFlow<(), Expr<'a>> {
        let remainder = self.lexer.remainder();
        let num_hashes = remainder.bytes().take_while(|&b| b == b'#').count();

        if remainder.as_bytes().get(num_hashes) != Some(&b'"') {
            let len = self.source.len();
            self.report_message("Raw hash string missing opening quote", len..len);
            return Break(());
        }

        // bump past hashes + quote
        self.lexer.bump(num_hashes + 1);

        let parser = StringParser {
            is_raw: true,
            i: 0,
            last_copy: 0,
        };
        self.parse_fstring_impl(parser, num_hashes)
    }

    /// This implementation is both a manual lexer and manual parser
    /// While its totally doable with Logos, I found this much easier
    fn parse_fstring_impl(
        &mut self,
        mut str_parser: StringParser,
        num_hashes: usize,
    ) -> ControlFlow<(), Expr<'a>> {
        let mut parts = Vec::new_in(self.arena);
        let remainder = self.lexer.remainder();
        let mut string_buf: Option<String> = None;

        while str_parser.i < remainder.len() {
            match str_parser.handle_char(remainder, &mut string_buf) {
                Ok(true) => continue, // already handled
                Ok(false) => {}
                Err(e) => {
                    let len = self.source.len();
                    self.report_message(format!("{}", e), len..len);
                    return Break(());
                }
            }

            let bytes = remainder.as_bytes();

            match bytes[str_parser.i] {
                // escaped braces `{{`
                b'{' if bytes.get(str_parser.i + 1) == Some(&b'{') => {
                    let buf = get_or_init_buffer(&mut string_buf);
                    buf.push_str(&remainder[str_parser.last_copy..str_parser.i]);
                    buf.push('{');
                    str_parser.i += 2;
                    str_parser.last_copy = str_parser.i;
                }

                // escaped braces `}}`
                b'}' if bytes.get(str_parser.i + 1) == Some(&b'}') => {
                    let buf = get_or_init_buffer(&mut string_buf);
                    buf.push_str(&remainder[str_parser.last_copy..str_parser.i]);
                    buf.push('}');
                    str_parser.i += 2;
                    str_parser.last_copy = str_parser.i;
                }

                // start interp
                b'{' => {
                    flush_string(
                        &mut parts,
                        &mut string_buf,
                        &remainder[str_parser.last_copy..str_parser.i],
                        self.arena,
                    );

                    // skip {
                    str_parser.i += 1;

                    let interp_slice = &remainder[str_parser.i..];
                    let (interp_end, format_start) = match self.find_interpolation_end(interp_slice)
                    {
                        Ok(result) => result,
                        Err(msg) => {
                            let len = self.source.len();
                            self.report_message(msg, len..len);
                            return Break(());
                        }
                    };

                    let expr_source = &interp_slice[..interp_end];

                    // swap lexer to parse interp
                    let new_lexer =
                        Token::lexer_with_extras(expr_source, LexerExtras { arena: self.arena })
                            .spanned();
                    let saved_lexer = mem::replace(&mut self.lexer, new_lexer);

                    let saved_current = self.current.take();
                    let saved_next = self.next.take();

                    // re-fetch tokens
                    self.current = self.fetch_next_token();
                    self.next = self.fetch_next_token();

                    // parse expr
                    let expr = match self.parse_expr(true) {
                        Continue(e) => e,
                        Break(()) => {
                            // restore
                            self.lexer = saved_lexer;
                            self.current = saved_current;
                            self.next = saved_next;
                            return Break(());
                        }
                    };

                    // parse format spec
                    let format = if let Some(fmt_start) = format_start {
                        let format_str = &interp_slice[fmt_start..];
                        // Find the closing }
                        let fmt_end = format_str
                            .bytes()
                            .position(|b| b == b'}')
                            .unwrap_or(format_str.len());
                        let format_str = &format_str[..fmt_end];

                        match parse_format_spec(format_str) {
                            Ok(fmt) => Some(fmt),
                            Err(e) => {
                                // restore
                                self.lexer = saved_lexer;
                                self.current = saved_current;
                                self.next = saved_next;

                                let len = self.source.len();
                                self.report_message(format!("{}", e), len..len);
                                return Break(());
                            }
                        }
                    } else {
                        None
                    };

                    // restore lexer
                    self.lexer = saved_lexer;
                    self.current = saved_current;
                    self.next = saved_next;

                    parts.push(FStringPart::Interp { expr, format });

                    // advance past the interpolation
                    let skip_len = if format_start.is_some() {
                        // find the } after format spec
                        interp_slice[interp_end..]
                            .bytes()
                            .position(|b| b == b'}')
                            .map(|pos| interp_end + pos + 1)
                            .unwrap_or(interp_end + 1)
                    } else {
                        // closing '}'
                        interp_end + 1
                    };

                    str_parser.i += skip_len;
                    str_parser.last_copy = str_parser.i;
                    string_buf = None;
                }

                // unexpected '}'
                b'}' => {
                    let len = self.source.len();
                    // TODO make report function
                    self.report_message("Unexpected '}' in f-string", len..len);
                    return Break(());
                }

                // closing quote
                b'"' => {
                    if num_hashes > 0
                        && !check_closing_hashes(&remainder[str_parser.i + 1..], num_hashes)
                    {
                        str_parser.i += 1;
                        continue;
                    }

                    flush_string(
                        &mut parts,
                        &mut string_buf,
                        &remainder[str_parser.last_copy..str_parser.i],
                        self.arena,
                    );

                    // consume the '"' + hashes
                    self.lexer.bump(str_parser.i + 1 + num_hashes);

                    // refresh
                    self.current = self.fetch_next_token();
                    self.next = self.fetch_next_token();

                    return Continue(Expr::FString(parts));
                }

                _ => str_parser.i += 1,
            }
        }

        let len = self.source.len();
        // TODO make report function
        self.report_message("Unterminated f-string", len..len);
        Break(())
    }

    fn find_interpolation_end(&self, input: &str) -> Result<(usize, Option<usize>), &'static str> {
        let mut depth = 1;
        let mut ternary_depth = 0;
        let mut lex = Token::lexer_with_extras(input, LexerExtras { arena: self.arena });

        while let Some(result) = lex.next() {
            let span = lex.span();

            match result {
                Ok(Token::OpenBrace) => depth += 1,
                Ok(Token::CloseBrace) => {
                    depth -= 1;
                    if depth == 0 {
                        return Ok((span.start, None));
                    }
                }
                Ok(Token::Question) => ternary_depth += 1,
                Ok(Token::Colon) if depth == 1 && ternary_depth == 0 => {
                    return Ok((span.start, Some(span.end)));
                }
                Ok(Token::Colon) if ternary_depth > 0 => {
                    ternary_depth -= 1;
                }
                Err(_) => return Err("Lexical error in interpolation"),
                _ => {}
            }
        }

        Err("Unterminated interpolation in f-string")
    }
}

fn parse_format_spec(input: &str) -> Result<FStringFormat, &'static str> {
    let mut fmt = FStringFormat::default();
    let bytes = input.as_bytes();
    let mut i = 0;

    if i >= bytes.len() {
        return Ok(fmt);
    }

    // if we have align, then we know
    // first char is the fill
    if i + 1 < bytes.len() {
        let is_align = matches!(bytes[i + 1], b'<' | b'>' | b'^' | b'=');
        if is_align {
            fmt.fill_char = Some(bytes[i] as char);
            i += 1;
        }
    }

    if i < bytes.len() {
        fmt.align = match bytes[i] {
            b'<' => {
                i += 1;
                Some(Align::Left)
            }
            b'>' => {
                i += 1;
                Some(Align::Right)
            }
            b'^' => {
                i += 1;
                Some(Align::Center)
            }
            b'=' => {
                i += 1;
                Some(Align::AfterSign)
            }
            _ => None,
        };
    }

    if i < bytes.len() {
        match bytes[i] {
            b'+' => {
                fmt.sign = Sign::Always;
                i += 1;
            }
            b'-' => {
                fmt.sign = Sign::OnlyNegative;
                i += 1;
            }
            b' ' => {
                fmt.sign = Sign::SpacePositiveMinusNegative;
                i += 1;
            }
            _ => {}
        }
    }

    if i < bytes.len() && bytes[i] == b'#' {
        fmt.alt_form = true;
        i += 1;
    }

    if i < bytes.len() && bytes[i] == b'0' {
        fmt.zero_pad = true;
        i += 1;
    }

    if i < bytes.len() && bytes[i].is_ascii_digit() {
        let start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        let width_str = std::str::from_utf8(&bytes[start..i]).unwrap();
        fmt.width = Some(width_str.parse().unwrap());
    }

    if i < bytes.len() {
        match bytes[i] {
            b',' => {
                fmt.grouping = Some(Grouping::Comma);
                i += 1;
            }
            b'_' => {
                fmt.grouping = Some(Grouping::Underscore);
                i += 1;
            }
            _ => {}
        }
    }

    if i < bytes.len() && bytes[i] == b'.' {
        i += 1;
        let start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if start == i {
            return Err("Empty precision in format spec");
        }
        let precision_str = std::str::from_utf8(&bytes[start..i]).unwrap();
        fmt.precision = Some(precision_str.parse().unwrap());
    }

    if i < bytes.len() {
        fmt.type_spec = Some(match bytes[i] {
            b's' => TypeSpec::String,
            b'b' => TypeSpec::Binary,
            b'c' => TypeSpec::Character,
            b'd' => TypeSpec::Decimal,
            b'o' => TypeSpec::Octal,
            b'x' => TypeSpec::HexLower,
            b'X' => TypeSpec::HexUpper,
            b'e' => TypeSpec::ExpLower,
            b'E' => TypeSpec::ExpUpper,
            b'f' => TypeSpec::FixedLower,
            b'F' => TypeSpec::FixedUpper,
            b'g' => TypeSpec::GeneralLower,
            b'G' => TypeSpec::GeneralUpper,
            b'%' => TypeSpec::Percentage,
            b'n' => TypeSpec::Number,
            _ => return Err("Invalid type specifier in format spec"),
        });
        i += 1;
    }

    if i != bytes.len() {
        return Err("Unexpected character in format spec");
    }

    Ok(fmt)
}

fn get_or_init_buffer(buffer: &mut Option<String>) -> &mut String {
    buffer.get_or_insert_with(|| String::with_capacity(32))
}

fn flush_string<'a>(
    parts: &mut Vec<'a, FStringPart<'a>>,
    buffer: &mut Option<String>,
    remaining_slice: &'a str,
    arena: &'a bumpalo::Bump,
) {
    let content = if let Some(s) = buffer {
        s.push_str(remaining_slice);
        arena.alloc_str(s) as &'a str
    } else if !remaining_slice.is_empty() {
        remaining_slice
    } else {
        return; // dont emit empty strings
    };

    if !content.is_empty() {
        parts.push(FStringPart::String(content));
    }

    *buffer = None;
}
