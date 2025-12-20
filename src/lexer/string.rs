use crate::lexer::{
    error::LexicalError,
    tokens::{Literal, Token},
};
use logos::Lexer;

#[derive(Default)]
pub struct StringParser {
    pub i: usize,
    pub last_copy: usize,
    pub is_raw: bool,
}

impl StringParser {
    /// Handles common string parsing logic (escapes, line continuation, normalization)
    /// Returns true if this character was handled, false if caller should handle it
    pub fn handle_char(
        &mut self,
        remainder: &str,
        string_buffer: &mut Option<String>,
    ) -> Result<bool, LexicalError> {
        match remainder.as_bytes()[self.i] {
            // string continuation (backslash followed by newline)
            b'\\'
                if !self.is_raw
                    && matches!(
                        remainder.as_bytes().get(self.i + 1),
                        Some(&b'\n') | Some(&b'\r')
                    ) =>
            {
                let buf = ensure_unescaped(string_buffer);
                buf.push_str(&remainder[self.last_copy..self.i]);

                self.i += 1; // skip backslash

                // skip \n, \r, or \r\n
                if remainder.as_bytes()[self.i] == b'\r' {
                    self.i += 1;
                    if remainder.as_bytes().get(self.i) == Some(&b'\n') {
                        self.i += 1;
                    }
                } else {
                    self.i += 1;
                }

                self.i += skip_whitespace(&remainder[self.i..]);
                self.last_copy = self.i;
                Ok(true)
            }

            // regular escape sequence
            b'\\' if !self.is_raw => {
                let buf = ensure_unescaped(string_buffer);
                buf.push_str(&remainder[self.last_copy..self.i]);

                let (ch, len) = parse_escape(&remainder[self.i..])?;
                buf.push(ch);
                self.i += len;
                self.last_copy = self.i;
                Ok(true)
            }

            // carriage return normalization (\r or \r\n -> \n)
            b'\r' => {
                let buf = ensure_unescaped(string_buffer);
                buf.push_str(&remainder[self.last_copy..self.i]);

                self.i += 1;
                if remainder.as_bytes().get(self.i) == Some(&b'\n') {
                    self.i += 1;
                }
                buf.push('\n');
                self.last_copy = self.i;
                Ok(true)
            }

            // caller should handle
            _ => Ok(false),
        }
    }
}

/// Normal string `"..."`
/// Handles escape sequences, string continuation, and line ending normalization
/// Cow (zero-copy if no escape sequences exist, otherwise allocates in Bump)
pub fn parse_string<'a>(lex: &mut Lexer<'a, Token<'a>>) -> Result<Literal<'a>, LexicalError> {
    let remainder = lex.remainder();
    let mut parser = StringParser::default();
    let mut unescaped: Option<String> = None;

    while parser.i < remainder.len() {
        if parser.handle_char(remainder, &mut unescaped)? {
            // was already handled -> skip
            continue;
        }

        match remainder.as_bytes()[parser.i] {
            b'"' => {
                lex.bump(parser.i + 1);
                return Ok(finalize_string(
                    unescaped,
                    &remainder[parser.last_copy..parser.i],
                    lex,
                ));
            }
            _ => parser.i += 1,
        }
    }

    Err(LexicalError::UnterminatedString)
}

/// `r"..."`
/// No escape sequences, but line endings are normalized
pub fn parse_raw_string<'a>(lex: &mut Lexer<'a, Token<'a>>) -> Result<Literal<'a>, LexicalError> {
    parse_raw_string_with_hashes(lex, 0)
}

/// `r#"..."#`, `r##"..."##`, etc.
/// No escape sequences, but line endings are normalized
pub fn parse_raw_hash_string<'a>(
    lex: &mut Lexer<'a, Token<'a>>,
) -> Result<Literal<'a>, LexicalError> {
    let remainder = lex.remainder();

    // already matched r# -> start at 1
    let num_hashes = 1 + remainder.bytes().take_while(|&b| b == b'#').count();

    // verify opening quote exists after the hashes
    if remainder.as_bytes().get(num_hashes - 1) != Some(&b'"') {
        return Err(LexicalError::RawHashStringNoQuote);
    }

    parse_raw_string_with_hashes(lex, num_hashes)
}

fn parse_raw_string_with_hashes<'a>(
    lex: &mut Lexer<'a, Token<'a>>,
    num_hashes: usize,
) -> Result<Literal<'a>, LexicalError> {
    let remainder = lex.remainder();
    let start = num_hashes;
    let mut parser = StringParser {
        is_raw: true,
        i: start, // start after opening quote
        last_copy: start,
    };
    let mut normalized: Option<String> = None;

    while parser.i < remainder.len() {
        if parser.handle_char(remainder, &mut normalized)? {
            // was already handled -> skip
            continue;
        }

        match remainder.as_bytes()[parser.i] {
            b'"' => {
                if check_closing_hashes(&remainder[parser.i + 1..], num_hashes) {
                    let end_pos = parser.i + 1 + num_hashes;
                    lex.bump(end_pos);

                    return Ok(finalize_string(
                        normalized,
                        &remainder[parser.last_copy..parser.i],
                        lex,
                    ));
                }
                parser.i += 1;
            }
            _ => parser.i += 1,
        }
    }

    Err(LexicalError::UnterminatedRawString)
}

/// Check if the input starts with exactly `count` hash symbols
pub fn check_closing_hashes(input: &str, count: usize) -> bool {
    input.len() >= count
        && input[..count].bytes().all(|b| b == b'#')
        && input.as_bytes().get(count).is_none_or(|&b| b != b'#')
}

/// Returns the character and the number of bytes consumed
pub fn parse_escape(input: &str) -> Result<(char, usize), LexicalError> {
    let bytes = input.as_bytes();

    if bytes.len() < 2 {
        return Err(LexicalError::ShortEscapeSequence);
    }

    match bytes[1] {
        b'\'' => Ok(('\'', 2)),
        b'"' => Ok(('"', 2)),

        b'n' => Ok(('\n', 2)),
        b'r' => Ok(('\r', 2)),
        b't' => Ok(('\t', 2)),
        b'\\' => Ok(('\\', 2)),
        b'0' => Ok(('\0', 2)),

        b'x' => parse_hex_escape(input),

        b'u' => parse_unicode_escape(input, false),
        b'U' => parse_unicode_escape(input, true),

        c => Err(LexicalError::InvalidEscapeSequence(c as char)),
    }
}

/// `\xHH`
fn parse_hex_escape(input: &str) -> Result<(char, usize), LexicalError> {
    let bytes = input.as_bytes();

    if bytes.len() < 4 {
        return Err(LexicalError::ShortHexEscapeSequence);
    }

    let first = hex_digit_value(bytes[2]).ok_or(LexicalError::InvalidHexDigit)?;
    let second = hex_digit_value(bytes[3]).ok_or(LexicalError::InvalidHexDigit)?;
    let value = first * 16 + second;

    if value > 0x7F {
        return Err(LexicalError::HexEscapeSequenceTooBig(value));
    }

    Ok((value as char, 4))
}

/// Handles basically any format
fn parse_unicode_escape(input: &str, is_big_u: bool) -> Result<(char, usize), LexicalError> {
    let bytes = input.as_bytes();

    // `\u{...}`
    if !is_big_u && bytes.get(2) == Some(&b'{') {
        let closing = input
            .bytes()
            .position(|b| b == b'}')
            .ok_or(LexicalError::UnicodeEscapeMissingCloseBrace)?;

        let hex_str = &input[3..closing];
        if hex_str.is_empty() {
            return Err(LexicalError::EmptyUnicodeEscape);
        }

        let value = parse_hex_number(hex_str)?;
        let ch = char::from_u32(value).ok_or(LexicalError::InvalidUnicodeCodePoint(value))?;

        return Ok((ch, closing + 1));
    }

    // `\uXXXX` or `\UXXXXXXXX`
    let num_digits = if is_big_u { 8 } else { 4 };
    let start = 2;
    let end = start + num_digits;

    if bytes.len() < end {
        return Err(LexicalError::ShortEscapeSequence);
    }

    let hex_str = &input[start..end];
    let value = parse_hex_number(hex_str)?;
    let ch = char::from_u32(value).ok_or(LexicalError::InvalidUnicodeCodePoint(value))?;

    Ok((ch, end))
}

fn parse_hex_number(s: &str) -> Result<u32, LexicalError> {
    let mut value: u32 = 0;

    for b in s.bytes() {
        if b == b'_' {
            continue;
        }

        let digit = hex_digit_value(b).ok_or(LexicalError::InvalidHexDigit)?;
        value = value
            .checked_mul(16)
            .and_then(|v| v.checked_add(digit as u32))
            .ok_or(LexicalError::UnicodeEscapeOverflow)?;
    }

    Ok(value)
}

fn hex_digit_value(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

pub fn skip_whitespace(input: &str) -> usize {
    input
        .bytes()
        .take_while(|&b| matches!(b, b' ' | b'\t' | b'\n'))
        .count()
}

fn ensure_unescaped(unescaped: &mut Option<String>) -> &mut String {
    unescaped.get_or_insert_with(|| String::with_capacity(10))
}

fn finalize_string<'a>(
    mut unescaped: Option<String>,
    remaining: &'a str,
    lex: &Lexer<'a, Token<'a>>,
) -> Literal<'a> {
    Literal::String(match &mut unescaped {
        Some(s) => {
            s.push_str(remaining);
            lex.extras.arena.alloc_str(s)
        }
        None => remaining,
    })
}

#[cfg(test)]
mod tests {
    use crate::lexer::tokens::{LexerExtras, Literal};

    use super::*;
    use bumpalo::Bump;
    use logos::Logos;

    fn assert_eq(input: &str, res: Result<Token, LexicalError>) {
        let arena = Bump::new();
        let mut lexer = Token::lexer_with_extras(input, LexerExtras { arena: &arena });
        assert_eq!(lexer.next().unwrap(), res);
    }

    fn assert_eq_str(input: &str, expected: &str) {
        assert_eq(input, Ok(Token::Literal(Literal::String(expected))));
    }

    fn assert_eq_err(input: &str, expected: LexicalError) {
        assert_eq(input, Err(expected));
    }

    // TODO more test cases

    #[test]
    fn test_regular_strings() {
        assert_eq_str(r#""hello""#, "hello");

        assert_eq_str(r#""a\nb\tc\\d\"e\'f""#, "a\nb\tc\\d\"e'f");
        assert_eq_str(r#""\x41\x42""#, "AB");
        assert_eq_str(r#""\0null""#, "\0null");

        assert_eq_str("\"hello\\\n  world\"", "helloworld");
        assert_eq_str("\"hello\\\r\n  world\"", "helloworld");

        assert_eq_str("\"hello\rworld\"", "hello\nworld");
        assert_eq_str("\"hello\r\nworld\"", "hello\nworld");
    }

    #[test]
    fn test_unicode_escapes() {
        assert_eq_str(r#""\u0041""#, "A");

        assert_eq_str(r#""\U00000041""#, "A");

        assert_eq_str(r#""\u{41}""#, "A");
        assert_eq_str(r#""\u{1F600}""#, "😀");
        assert_eq_str(r#""\u{1_F6_00}""#, "😀");
    }

    #[test]
    fn test_raw_strings() {
        assert_eq_str(r#"r"hello\nworld""#, r"hello\nworld");

        assert_eq_str("r\"hello\rworld\"", "hello\nworld");

        assert_eq_str(r##"r#"hello"world"#"##, r#"hello"world"#);

        assert_eq_str(r###"r##"hello"#world"##"###, r##"hello"#world"##);
        assert_eq_str(r####"r###"a"##b"###"####, r###"a"##b"###);

        assert_eq_str(r###"r##"test"#more"##"###, r##"test"#more"##);
    }

    #[test]
    fn test_errors() {
        assert_eq_err(r#""hello"#, LexicalError::UnterminatedString);
        assert_eq_err(r#""\""#, LexicalError::UnterminatedString);
        assert_eq_err(r#"r"hello"#, LexicalError::UnterminatedRawString);
        assert_eq_err(r##"r#"hello"##, LexicalError::UnterminatedRawString);

        assert_eq_err(r#""\q""#, LexicalError::InvalidEscapeSequence('q'));

        assert_eq_err(r#""\xGG""#, LexicalError::InvalidHexDigit);
        assert_eq_err(r#""\x""#, LexicalError::ShortHexEscapeSequence);
        assert_eq_err(r#""\xFF""#, LexicalError::HexEscapeSequenceTooBig(0xFF));

        assert_eq_err(r#""\u{GGGG}""#, LexicalError::InvalidHexDigit);
        assert_eq_err(
            r#""\u{110000}""#,
            LexicalError::InvalidUnicodeCodePoint(0x110000),
        );
        assert_eq_err(r#""\u{}""#, LexicalError::EmptyUnicodeEscape);
        assert_eq_err(r#""\u{123""#, LexicalError::UnicodeEscapeMissingCloseBrace);

        assert_eq_err(r####"r##test"##"####, LexicalError::RawHashStringNoQuote);
    }
}
