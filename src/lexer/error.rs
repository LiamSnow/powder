#[derive(thiserror::Error, Default, Debug, Clone, PartialEq, Eq)]
pub enum LexicalError {
    #[default]
    #[error("Invalid token")]
    InvalidToken,

    #[error("Unterminated string")]
    UnterminatedString,
    #[error(r##"Unterminated raw string `r""` or `r#""#`"##)]
    UnterminatedRawString,
    #[error(r##"Raw hash string `r#""#` missing opening quote"##)]
    RawHashStringNoQuote,
    #[error(
        r"Incomplete escape sequence in string, \
        maybe you ended a string with a `\` accidentally?"
    )]
    ShortEscapeSequence,
    #[error("`\\{0}` is not a valid escape sequence")]
    InvalidEscapeSequence(char),
    #[error(
        r"Incomplete hex escape sequence (`\xHH`) in string, \
        maybe you ended a string with a `\x` accidentally?"
    )]
    ShortHexEscapeSequence,
    #[error(r"Hex escape sequence `\x{0:2X}` is too big. Must <= 0x7F")]
    HexEscapeSequenceTooBig(u8),
    #[error("Invalid hex digit in escape sequence")]
    InvalidHexDigit,
    #[error(r"Unicode escape sequence `\u{{...}}` missing closing brace")]
    UnicodeEscapeMissingCloseBrace,
    #[error(r"Unicode escape sequence `\u{{}}` cannot be empty")]
    EmptyUnicodeEscape,
    #[error("Invalid unicode code point: 0x{0:X}")]
    InvalidUnicodeCodePoint(u32),
    #[error("Hex number too large in unicode escape")]
    UnicodeEscapeOverflow,

    #[error("Integer overflow")]
    IntegerOverflow,
    #[error("Invalid digit '{digit}' in base {base} number (expected digits 0-{max})")]
    InvalidDigit { digit: char, base: u32, max: char },
    #[error("Expected digits after number prefix")]
    NoDigitsAfterPrefix,
    #[error("Float overflow")]
    FloatOverflow,
    #[error("Missing exponent after 'e' or 'E'")]
    MissingExponent,
    #[error("Exponent overflow")]
    ExponentOverflow,
}
