use crate::lexer::{error::*, number::parse_number, string::*};
use derive_more::Display;
use logos::Logos;

#[derive(Clone)]
pub struct LexerExtras<'a> {
    pub arena: &'a bumpalo::Bump,
}

impl<'a> Default for LexerExtras<'a> {
    fn default() -> Self {
        unreachable!("Powder LexerExtras ::Default called");
    }
}

#[derive(Logos, Clone, Debug, PartialEq, Display)]
#[logos(skip r"[ \t\r\n\f]+")]
#[logos(skip r"//[^\n]*")]
#[logos(skip r"/\*(?:[^*]|\*[^/])*\*/")]
#[logos(error = LexicalError)]
#[logos(extras = LexerExtras<'s>)]
pub enum Token<'a> {
    #[display("mod")]
    #[token("mod")]
    Mod,
    #[display("use")]
    #[token("use")]
    Use,
    #[display("const")]
    #[token("const")]
    Const,
    #[display("let")]
    #[token("let")]
    Let,
    #[display("fn")]
    #[token("fn")]
    Fn,
    #[display("struct")]
    #[token("struct")]
    Struct,
    #[display("enum")]
    #[token("enum")]
    Enum,
    #[display("type")]
    #[token("type")]
    Type,
    #[display("dashboard")]
    #[token("dashboard")]
    Dashboard,
    #[display("element")]
    #[token("element")]
    Element,
    #[display("if")]
    #[token("if")]
    If,
    #[display("else")]
    #[token("else")]
    Else,
    #[display("for")]
    #[token("for")]
    For,
    #[display("in")]
    #[token("in")]
    In,
    #[display("while")]
    #[token("while")]
    While,
    #[display("break")]
    #[token("break")]
    TBreak,
    #[display("continue")]
    #[token("continue")]
    TContinue,
    #[display("return")]
    #[token("return")]
    Return,
    #[display("as")]
    #[token("as")]
    As,

    #[display("int")]
    #[token("int")]
    IntType,
    #[display("float")]
    #[token("float")]
    FloatType,
    #[display("string")]
    #[token("string")]
    StringType,
    #[display("bool")]
    #[token("bool")]
    BoolType,

    #[display("identifier {_0}")]
    #[regex(r#"[\p{XID_Start}_]\p{XID_Continue}*"#, |lex| lex.slice())]
    Ident(&'a str),

    #[display("{_0}")]
    #[regex(r"[0-9]", parse_number)]
    #[token("true", |_| Literal::Bool(true))]
    #[token("false", |_| Literal::Bool(false))]
    #[token("\"", parse_string)]
    #[token("r\"", parse_raw_string)]
    #[token("r#", parse_raw_hash_string)]
    Literal(Literal<'a>),

    #[display("f-string")]
    #[token("f\"")]
    FString,
    #[display("fr-string")]
    #[token("rf\"")]
    #[token("fr\"")]
    FStringRaw,
    #[display("fr#-string")]
    #[token("rf#")]
    #[token("fr#")]
    FStringRawHash,

    #[display("=")]
    #[token("=")]
    Eq,
    #[display("+=")]
    #[token("+=")]
    PlusEq,
    #[display("-=")]
    #[token("-=")]
    MinusEq,
    #[display("*=")]
    #[token("*=")]
    StarEq,
    #[display("/=")]
    #[token("/=")]
    SlashEq,
    #[display("%=")]
    #[token("%=")]
    PercentEq,
    #[display("**=")]
    #[token("**=")]
    StarStarEq,
    #[display("^=")]
    #[token("^=")]
    CaretEq,
    #[display("&=")]
    #[token("&=")]
    AndEq,
    #[display("|=")]
    #[token("|=")]
    OrEq,
    #[display("<<=")]
    #[token("<<=")]
    ShlEq,
    #[display(">>=")]
    #[token(">>=")]
    ShrEq,

    #[display("+")]
    #[token("+")]
    Plus,
    #[display("-")]
    #[token("-")]
    Minus,
    #[display("*")]
    #[token("*")]
    Star,
    #[display("/")]
    #[token("/")]
    Slash,
    #[display("%")]
    #[token("%")]
    Percent,
    #[display("**")]
    #[token("**")]
    StarStar,
    #[display("==")]
    #[token("==")]
    EqEq,
    #[display("!=")]
    #[token("!=")]
    Neq,
    #[display("<")]
    #[token("<")]
    Lt,
    #[display("<=")]
    #[token("<=")]
    Le,
    #[display(">")]
    #[token(">")]
    Gt,
    #[display(">=")]
    #[token(">=")]
    Ge,
    #[display("&&")]
    #[token("&&")]
    AndAnd,
    #[display("||")]
    #[token("||")]
    OrOr,
    #[display("^")]
    #[token("^")]
    Caret,
    #[display("&")]
    #[token("&")]
    And,
    #[display("|")]
    #[token("|")]
    Or,
    #[display("<<")]
    #[token("<<")]
    Shl,
    #[display(">>")]
    #[token(">>")]
    Shr,
    #[display("!")]
    #[token("!")]
    Bang,

    #[display(":")]
    #[token(":")]
    Colon,
    #[display("::")]
    #[token("::")]
    ColonColon,
    #[display("{{")]
    #[token("{")]
    OpenBrace,
    #[display("}}")]
    #[token("}")]
    CloseBrace,
    #[display("(")]
    #[token("(")]
    OpenParen,
    #[display(")")]
    #[token(")")]
    CloseParen,
    #[display("[")]
    #[token("[")]
    OpenBracket,
    #[display("]")]
    #[token("]")]
    CloseBracket,
    #[display(";")]
    #[token(";")]
    SemiColon,
    #[display(",")]
    #[token(",")]
    Comma,
    #[display(".")]
    #[token(".")]
    Period,
    #[display("->")]
    #[token("->")]
    RArrow,
    #[display("?")]
    #[token("?")]
    Question,
    #[display("..")]
    #[token("..")]
    DotDot,
    #[display("..=")]
    #[token("..=")]
    DotDotEq,

    #[display("Error")]
    Error,
}

#[derive(Clone, Debug, PartialEq, Display)]
pub enum Literal<'a> {
    #[display("int({_0})")]
    Int(i64),
    #[display("float({_0})")]
    Float(f64),
    #[display("bool({_0})")]
    Bool(bool),
    #[display("string(\"{_0}\")")]
    String(&'a str),
}
