use crate::lexer::{error::LexicalError, tokens::Token};
use crate::parser::{Parser, SpannedToken};
use ariadne::{Color, Label, Report, ReportKind};
use derive_more::Display;
use std::ops::{ControlFlow, Range};

#[derive(Debug, Clone, PartialEq)]
pub struct ContextFrame {
    pub kind: ContextKind,
    pub start_span: Range<usize>,
}

// TODO move all context stuff to new context.rs file

#[derive(Debug, Clone, Copy, PartialEq, Display)]
pub enum ContextKind {
    #[display("function definition")]
    FunctionDef,
    #[display("function parameters")]
    FunctionParams,
    #[display("struct definition")]
    StructDef,
    #[display("enum definition")]
    EnumDef,
    #[display("module")]
    Module,
    #[display("element definition")]
    ElementDef,
    #[display("struct instantiation")]
    StructInst,
    #[display("loop")]
    Loop,
    #[display("block")]
    Block,
    #[display("list")]
    List,
    #[display("parenthesized expression")]
    ParenExpr,
    #[display("function call")]
    FnCall,
    #[display("tuple")]
    Tuple,
    #[display("interpolation")]
    Interpolation,
}

impl ContextKind {
    pub fn closing_token(&self) -> Option<Token<'static>> {
        use ContextKind::*;
        match self {
            FunctionDef | StructDef | EnumDef | Module | ElementDef | Block | StructInst | Loop => {
                Some(Token::CloseBrace)
            }

            FunctionParams | ParenExpr | FnCall | Tuple => Some(Token::CloseParen),

            List => Some(Token::CloseBracket),

            _ => None,
        }
    }
}

impl<'a> Parser<'a> {
    pub fn push_context(&mut self, kind: ContextKind, start_span: Range<usize>) {
        self.stack.push(ContextFrame { kind, start_span });
    }

    pub fn pop_context(&mut self) {
        self.stack.pop();
    }

    /// Ensures the context is always popped even on Break(())
    pub fn with_context<T, F>(
        &mut self,
        kind: ContextKind,
        start_span: Range<usize>,
        f: F,
    ) -> ControlFlow<(), T>
    where
        F: FnOnce(&mut Self) -> ControlFlow<(), T>,
    {
        self.push_context(kind, start_span);
        let result = f(self);
        self.pop_context();
        result
    }

    pub fn in_top_level(&self) -> bool {
        match self.stack.last() {
            None => true,
            Some(frame) => matches!(frame.kind, ContextKind::Module),
        }
    }

    pub fn in_function_or_element(&self) -> bool {
        for frame in self.stack.iter().rev() {
            if matches!(
                frame.kind,
                ContextKind::FunctionDef | ContextKind::ElementDef
            ) {
                return true;
            }
        }
        false
    }

    pub fn in_function(&self) -> bool {
        for frame in self.stack.iter().rev() {
            if matches!(frame.kind, ContextKind::FunctionDef) {
                return true;
            }
        }
        false
    }

    pub fn in_loop(&self) -> bool {
        for frame in self.stack.iter().rev() {
            if matches!(frame.kind, ContextKind::Loop) {
                return true;
            }
        }
        false
    }

    pub fn in_element(&self) -> bool {
        for frame in self.stack.iter().rev() {
            if matches!(frame.kind, ContextKind::ElementDef) {
                return true;
            }
        }
        false
    }

    pub fn report_lexical_error(&mut self, span: Range<usize>, err: LexicalError) {
        let report = Report::build(ReportKind::Error, (self.filename, span.clone()))
            .with_message("Lexical Error")
            .with_label(
                Label::new((self.filename, span))
                    .with_message(err.to_string())
                    .with_color(Color::Red),
            )
            .finish();

        self.errors.push(report);
    }

    pub fn report_expected_token(&mut self, expected: &Token<'a>, found: SpannedToken<'a>) {
        let (found_tok, span) = found;

        if let Some(frame) = self.stack.last().cloned() {
            if let Some(closer) = frame.kind.closing_token() {
                if std::mem::discriminant(expected) == std::mem::discriminant(&closer) {
                    self.report_unclosed_delimiter(&frame, span);
                    return;
                }
            }
        }

        let report = Report::build(ReportKind::Error, (self.filename, span.clone()))
            .with_message(format!("Expected '{}', found '{}'", expected, found_tok))
            .with_label(
                Label::new((self.filename, span))
                    .with_message(format!("Expected '{}'", expected))
                    .with_color(Color::Red),
            )
            .finish();

        self.errors.push(report);
    }

    fn report_unclosed_delimiter(&mut self, frame: &ContextFrame, error_span: Range<usize>) {
        let expected = frame.kind.closing_token().unwrap();

        let report = Report::build(ReportKind::Error, (self.filename, error_span.clone()))
            .with_message(format!("Unclosed {}", frame.kind))
            .with_label(
                Label::new((self.filename, error_span))
                    .with_message(format!(
                        "Expected '{}' to close this {}",
                        expected, frame.kind
                    ))
                    .with_color(Color::Red)
                    .with_order(1),
            )
            .with_label(
                Label::new((self.filename, frame.start_span.clone()))
                    .with_message(format!("{} started here", frame.kind))
                    .with_color(Color::Cyan)
                    .with_order(2),
            )
            .finish();

        self.errors.push(report);
    }

    pub fn report_expected_ident(&mut self, found: SpannedToken<'a>) {
        let (tok, span) = found;

        let report = Report::build(ReportKind::Error, (self.filename, span.clone()))
            .with_message(format!("Expected identifier, found '{}'", tok))
            .with_label(
                Label::new((self.filename, span))
                    .with_message("Expected identifier here")
                    .with_color(Color::Red),
            )
            .finish();

        self.errors.push(report);
    }

    pub fn report_return_outside_function(&mut self, found: SpannedToken<'a>) {
        let (_, span) = found;

        let report = Report::build(ReportKind::Error, (self.filename, span.clone()))
            .with_message("Return statement outside of function")
            .with_label(
                Label::new((self.filename, span))
                    .with_message("Return is only allowed inside function bodies")
                    .with_color(Color::Red),
            )
            .finish();

        self.errors.push(report);
    }

    pub fn report_unexpected_top_level(&mut self, found: SpannedToken<'a>) {
        let (tok, span) = found;

        let report = Report::build(ReportKind::Error, (self.filename, span.clone()))
            .with_message(format!("Unexpected token '{}' at top level", tok))
            .with_label(
                Label::new((self.filename, span))
                    .with_message("Expected a declaration (fn, struct, mod, etc.)")
                    .with_color(Color::Red),
            )
            .finish();

        self.errors.push(report);
    }

    pub fn report_expected_type(&mut self, found: SpannedToken<'a>) {
        let (tok, span) = found;

        let report = Report::build(ReportKind::Error, (self.filename, span.clone()))
            .with_message(format!("Expected type, found '{}'", tok))
            .with_label(
                Label::new((self.filename, span))
                    .with_message("Expected a type (int, float, bool, string, or identifier)")
                    .with_color(Color::Red),
            )
            .finish();

        self.errors.push(report);
    }

    // TODO remove
    pub fn report_message(&mut self, msg: impl Into<String>, span: Range<usize>) {
        let msg = msg.into();

        let report = Report::build(ReportKind::Error, (self.filename, span.clone()))
            .with_message(&msg)
            .with_label(
                Label::new((self.filename, span))
                    .with_message(msg)
                    .with_color(Color::Red),
            )
            .finish();

        self.errors.push(report);
    }

    pub fn report_unexpected_eof(&mut self) {
        let len = self.source.len();
        let span = len..len;

        if let Some(frame) = self.stack.last() {
            let msg = format!("Unexpected end of file while parsing {}", frame.kind);
            let report = Report::build(ReportKind::Error, (self.filename, span.clone()))
                .with_message(&msg)
                .with_label(
                    Label::new((self.filename, span))
                        .with_message("Unexpected end of file")
                        .with_color(Color::Red)
                        .with_order(1),
                )
                .with_label(
                    Label::new((self.filename, frame.start_span.clone()))
                        .with_message(format!("{} started here", frame.kind))
                        .with_color(Color::Cyan)
                        .with_order(2),
                )
                .finish();

            self.errors.push(report);
            return;
        }

        self.report_message("Unexpected end of file", span);
    }

    pub fn report_expected_expression(&mut self, found: SpannedToken<'a>) {
        let (tok, span) = found;

        let report = Report::build(ReportKind::Error, (self.filename, span.clone()))
            .with_message(format!("Expected expression, found '{}'", tok))
            .with_label(
                Label::new((self.filename, span))
                    .with_message("Expected start of expression (e.g. number, string, identifier)")
                    .with_color(Color::Red),
            )
            .finish();

        self.errors.push(report);
    }

    pub fn report_unexpected_definition(&mut self, found: SpannedToken<'a>) {
        let (tok, span) = found;

        let report = Report::build(ReportKind::Error, (self.filename, span.clone()))
            .with_message(format!("Unexpected definition '{}'", tok))
            .with_label(
                Label::new((self.filename, span))
                    .with_message("Definitions (fn, struct, mod) are only allowed at the top level or inside modules")
                    .with_color(Color::Red),
            )
            .finish();

        self.errors.push(report);
    }

    pub fn report_unexpected_logic(&mut self, found: SpannedToken<'a>) {
        let (tok, span) = found;

        let report = Report::build(ReportKind::Error, (self.filename, span.clone()))
            .with_message(format!("Unexpected statement '{}'", tok))
            .with_label(
                Label::new((self.filename, span))
                    .with_message(
                        "Statements (let, if, loops) are only allowed inside functions or elements",
                    )
                    .with_color(Color::Red),
            )
            .finish();

        self.errors.push(report);
    }

    pub fn report_loop_control_outside_loop(&mut self, found: SpannedToken<'a>) {
        let (tok, span) = found;

        let report = Report::build(ReportKind::Error, (self.filename, span.clone()))
            .with_message(format!("'{}' outside of loop", tok))
            .with_label(
                Label::new((self.filename, span))
                    .with_message("This keyword is only valid inside a loop (for, while)")
                    .with_color(Color::Red),
            )
            .finish();

        self.errors.push(report);
    }

    pub fn report_dashboard_name_must_be_string(&mut self, found: SpannedToken<'a>) {
        let (_, span) = found;

        let report = Report::build(ReportKind::Error, (self.filename, span.clone()))
            .with_message("Dashboard name must be a string literal")
            .with_label(
                Label::new((self.filename, span))
                    .with_message("Expected a string literal (e.g. \"MyDashboard\")")
                    .with_color(Color::Red),
            )
            .finish();

        self.errors.push(report);
    }

    pub fn report_expected_statement_continuation(&mut self, found: SpannedToken<'a>) {
        let (tok, span) = found;

        let report = Report::build(ReportKind::Error, (self.filename, span.clone()))
            .with_message(format!(
                "Expected assignment, call, or element instantiation, found '{}'",
                tok
            ))
            .with_label(
                Label::new((self.filename, span))
                    .with_message("Expected '=', '+=', '(', or '{' after identifier")
                    .with_color(Color::Red),
            )
            .finish();

        self.errors.push(report);
    }

    pub fn report_expected_field_or_tuple(&mut self, found: SpannedToken<'a>) {
        let (tok, span) = found;

        let report = Report::build(ReportKind::Error, (self.filename, span.clone()))
            .with_message(format!(
                "Expected field name or tuple index, found '{}'",
                tok
            ))
            .with_label(
                Label::new((self.filename, span))
                    .with_message("Expected a field identifier or tuple index number")
                    .with_color(Color::Red),
            )
            .finish();

        self.errors.push(report);
    }

    pub fn report_missing_type_separator(
        &mut self,
        name: &str,
        anchor_span: Range<usize>,
        found: SpannedToken<'a>,
    ) {
        let (found_tok, found_span) = found;

        let report = Report::build(ReportKind::Error, (self.filename, anchor_span.clone()))
            .with_message(format!(
                "Expected ':' after '{}', found '{}'",
                name, found_tok
            ))
            .with_label(
                Label::new((self.filename, anchor_span))
                    .with_message(format!("Expected ':' and type after '{}'", name))
                    .with_color(Color::Red),
            )
            .with_label(
                Label::new((self.filename, found_span))
                    .with_message("Found this instead")
                    .with_color(Color::Yellow),
            )
            .finish();

        self.errors.push(report);
    }

    pub fn report_unknown_ident_statement(&mut self, ident: &str, span: Range<usize>) {
        // user typed foreign keyword (ex. "function")
        // give them advice on how to fix it
        if let Some(advice) = foreign_advice(ident) {
            let report = Report::build(ReportKind::Error, (self.filename, span.clone()))
                .with_message(format!("Keyword '{}' is not supported.", ident))
                .with_label(
                    Label::new((self.filename, span))
                        .with_message(advice)
                        .with_color(Color::Yellow),
                )
                .finish();

            self.errors.push(report);
            return;
        }

        // typo suggestion
        let valid_keywords = [
            "fn",
            "struct",
            "enum",
            "mod",
            "element",
            "dashboard",
            "type",
            "const",
            "use",
            "let",
            "if",
            "for",
            "while",
        ];

        let mut best_match = None;
        let mut best_score = 0.0;

        for kw in valid_keywords {
            let score = strsim::jaro_winkler(ident, kw);
            if score > 0.8 && score > best_score {
                best_score = score;
                best_match = Some(kw);
            }
        }

        let msg = if let Some(suggestion) = best_match {
            format!(
                "Unknown definition '{}'. Did you mean '{}'?",
                ident, suggestion
            )
        } else {
            format!("Unexpected identifier '{}'", ident)
        };

        let report = Report::build(ReportKind::Error, (self.filename, span.clone()))
            .with_message(&msg)
            .with_label(
                Label::new((self.filename, span))
                    .with_message("Unknown identifier")
                    .with_color(Color::Red),
            )
            .finish();

        self.errors.push(report);
    }

    pub fn report_elif(&mut self, span: Range<usize>) {
        let report = Report::build(ReportKind::Error, (self.filename, span.clone()))
            .with_message("'elif' is not supported.")
            .with_label(
                Label::new((self.filename, span))
                    .with_message("Use 'else if' for chained conditions")
                    .with_color(Color::Yellow),
            )
            .finish();

        self.errors.push(report);
    }

    pub fn report_mut(&mut self, span: Range<usize>) {
        let report = Report::build(ReportKind::Error, (self.filename, span.clone()))
            .with_message("Unnecessary 'mut' keyword")
            .with_label(
                Label::new((self.filename, span))
                    .with_message("Variables declared with 'let' are mutable by default")
                    .with_color(Color::Yellow),
            )
            .finish();

        self.errors.push(report);
    }

    pub fn report_foreign_unary_op(&mut self, found: SpannedToken<'a>) {
        let (tok, span) = found;
        let advice = match tok {
            Token::Ident("not") => "Use '!' for logical negation",
            _ => "Invalid unary operator",
        };
        self.report_foreign_syntax(span, format!("Invalid operator '{}'", tok), advice);
    }

    pub fn report_foreign_binary_op(&mut self, found: SpannedToken<'a>) {
        let (tok, span) = found;
        let advice = match tok {
            Token::Ident("and") => "Use '&&' for logical AND",
            Token::Ident("or") => "Use '||' for logical OR",
            Token::Ident("is") => "Use '==' for equality checks",
            _ => "Invalid binary operator",
        };
        self.report_foreign_syntax(span, format!("Invalid operator '{}'", tok), advice);
    }

    pub fn report_foreign_new(&mut self, found: SpannedToken<'a>) {
        let (tok, span) = found;
        self.report_foreign_syntax(
            span,
            format!("Keyword '{}' is not supported", tok),
            "Use struct instantiation syntax 'MyStruct { ... }'",
        );
    }

    fn report_foreign_syntax(&mut self, span: Range<usize>, msg: String, advice: &str) {
        let report = Report::build(ReportKind::Error, (self.filename, span.clone()))
            .with_message(msg)
            .with_label(
                Label::new((self.filename, span))
                    .with_message(advice)
                    .with_color(Color::Yellow),
            )
            .finish();
        self.errors.push(report);
    }

    pub fn report_capitalized_bool(&mut self, found: SpannedToken<'a>) {
        let (tok, span) = found;
        let suggestion = if tok == Token::Ident("True") {
            "true"
        } else {
            "false"
        };

        self.report_foreign_syntax(
            span,
            format!("Invalid identifier '{}'", tok),
            &format!("Booleans must be lowercase: '{}'", suggestion),
        );
    }
}

fn foreign_advice(name: &str) -> Option<&'static str> {
    match name {
        "function" | "func" | "fun" | "def" | "void" => Some("Use 'fn' to define functions."),

        "var" | "auto" => Some("Use 'let' to declare variables."),

        "class" | "interface" => {
            Some("Classes/Interfaces are not supported. Use 'struct' or 'element'.")
        }
        "extends" | "implements" => Some("Inheritance is not supported."),
        "new" => Some("Use struct instantiation syntax: 'MyStruct { ... }'."),
        "this" => Some("Use 'self'."),

        "switch" | "match" | "case" => {
            Some("'switch/match' is not supported. Use 'if/else' chains.")
        }
        "foreach" => Some("Use 'for item in collection' syntax."),
        "do" | "repeat" => Some("'do/repeat' loops are not supported. Use 'while' or 'for'."),
        "unless" | "until" => Some("Use 'if !condition' or 'while !condition'."),
        "goto" => Some("Goto is not supported."),
        "try" | "catch" | "except" | "finally" | "throw" | "raise" => {
            Some("Exceptions are not supported. Use Result types.")
        }

        "async" | "await" => Some("Async/await is not supported."),

        "import" | "require" | "include" => Some("Use 'use' to import modules."),
        "package" | "namespace" => Some("Use 'mod' to define modules."),

        "public" | "pub" | "private" | "protected" | "export" => {
            Some("Powder has no visibility modifiers.")
        }
        "static" => Some("Static items are not supported."),

        "loop" => Some("'loop' is not supported. Use `while true`"),

        "pass" => Some("Powder does not use 'pass'. Use an empty block '{}' or a comment."),

        _ => None,
    }
}
