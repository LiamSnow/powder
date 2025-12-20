use crate::lexer::{
    error::LexicalError,
    tokens::{Literal, Token},
};
use logos::Lexer;

pub fn parse_number<'a>(lex: &mut Lexer<'a, Token<'a>>) -> Result<Literal<'a>, LexicalError> {
    let first_digit = lex.slice();
    let remainder = lex.remainder();

    if first_digit == "0"
        && let Some(&b) = remainder.as_bytes().first()
    {
        match b {
            b'x' | b'X' => return parse_hex(remainder, lex),
            b'b' | b'B' => return parse_binary(remainder, lex),
            b'o' | b'O' => return parse_octal(remainder, lex),
            _ => {}
        }
    }

    parse_decimal(first_digit, remainder, lex)
}

fn parse_hex<'a>(
    remainder: &str,
    lex: &mut Lexer<'a, Token<'a>>,
) -> Result<Literal<'a>, LexicalError> {
    let bytes = remainder.as_bytes();

    let mut i = 1;
    let mut value: i64 = 0;
    let mut has_digits = false;

    while i < bytes.len() {
        match bytes[i] {
            b'_' => {
                i += 1;
                continue;
            }
            b'0'..=b'9' => {
                let digit = (bytes[i] - b'0') as i64;
                value = value
                    .checked_mul(16)
                    .and_then(|v| v.checked_add(digit))
                    .ok_or(LexicalError::IntegerOverflow)?;
                has_digits = true;
                i += 1;
            }
            b'a'..=b'f' => {
                let digit = (bytes[i] - b'a' + 10) as i64;
                value = value
                    .checked_mul(16)
                    .and_then(|v| v.checked_add(digit))
                    .ok_or(LexicalError::IntegerOverflow)?;
                has_digits = true;
                i += 1;
            }
            b'A'..=b'F' => {
                let digit = (bytes[i] - b'A' + 10) as i64;
                value = value
                    .checked_mul(16)
                    .and_then(|v| v.checked_add(digit))
                    .ok_or(LexicalError::IntegerOverflow)?;
                has_digits = true;
                i += 1;
            }
            _ => break,
        }
    }

    if !has_digits {
        return Err(LexicalError::NoDigitsAfterPrefix);
    }

    lex.bump(i);
    Ok(Literal::Int(value))
}

fn parse_binary<'a>(
    remainder: &str,
    lex: &mut Lexer<'a, Token<'a>>,
) -> Result<Literal<'a>, LexicalError> {
    let bytes = remainder.as_bytes();
    let mut i = 1;
    let mut value: i64 = 0;
    let mut has_digits = false;

    while i < bytes.len() {
        match bytes[i] {
            b'_' => {
                i += 1;
                continue;
            }
            b'0' | b'1' => {
                let digit = (bytes[i] - b'0') as i64;
                value = value
                    .checked_mul(2)
                    .and_then(|v| v.checked_add(digit))
                    .ok_or(LexicalError::IntegerOverflow)?;
                has_digits = true;
                i += 1;
            }
            b'2'..=b'9' => {
                return Err(LexicalError::InvalidDigit {
                    digit: bytes[i] as char,
                    base: 2,
                    max: '1',
                });
            }
            _ => break,
        }
    }

    if !has_digits {
        return Err(LexicalError::NoDigitsAfterPrefix);
    }

    lex.bump(i);
    Ok(Literal::Int(value))
}

fn parse_octal<'a>(
    remainder: &str,
    lex: &mut Lexer<'a, Token<'a>>,
) -> Result<Literal<'a>, LexicalError> {
    let bytes = remainder.as_bytes();
    let mut i = 1;
    let mut value: i64 = 0;
    let mut has_digits = false;

    while i < bytes.len() {
        match bytes[i] {
            b'_' => {
                i += 1;
                continue;
            }
            b'0'..=b'7' => {
                let digit = (bytes[i] - b'0') as i64;
                value = value
                    .checked_mul(8)
                    .and_then(|v| v.checked_add(digit))
                    .ok_or(LexicalError::IntegerOverflow)?;
                has_digits = true;
                i += 1;
            }
            b'8' | b'9' => {
                return Err(LexicalError::InvalidDigit {
                    digit: bytes[i] as char,
                    base: 8,
                    max: '7',
                });
            }
            _ => break,
        }
    }

    if !has_digits {
        return Err(LexicalError::NoDigitsAfterPrefix);
    }

    lex.bump(i);
    Ok(Literal::Int(value))
}

fn parse_decimal<'a>(
    first_digit: &str,
    remainder: &str,
    lex: &mut Lexer<'a, Token<'a>>,
) -> Result<Literal<'a>, LexicalError> {
    let bytes = remainder.as_bytes();
    let mut i = 0;
    let mut int_value: i64 = (first_digit.as_bytes()[0] - b'0') as i64;

    // integer part
    while i < bytes.len() {
        match bytes[i] {
            b'_' => {
                i += 1;
                continue;
            }
            b'0'..=b'9' => {
                let digit = (bytes[i] - b'0') as i64;
                int_value = int_value
                    .checked_mul(10)
                    .and_then(|v| v.checked_add(digit))
                    .ok_or(LexicalError::IntegerOverflow)?;
                i += 1;
            }
            _ => break,
        }
    }

    // EOF
    if i >= bytes.len() {
        lex.bump(i);
        return Ok(Literal::Int(int_value));
    }

    match bytes[i] {
        b'.' => {
            // EOF
            if i + 1 >= bytes.len() {
                lex.bump(i + 1);
                return Ok(Literal::Float(int_value as f64));
            }

            match bytes[i + 1] {
                b'0'..=b'9' => {
                    // normal `3.14`
                    parse_float_with_fraction(int_value, bytes, i, lex)
                }
                b'.' => {
                    // range `3..10` -> parse int part only so `..` token can parse
                    lex.bump(i);
                    Ok(Literal::Int(int_value))
                }
                b'f' => {
                    // `3.f`
                    lex.bump(i + 2);
                    Ok(Literal::Float(int_value as f64))
                }
                _ => {
                    // `3.`
                    lex.bump(i + 1);
                    Ok(Literal::Float(int_value as f64))
                }
            }
        }
        b'e' | b'E' => parse_float_with_exponent(int_value as f64, bytes, i, lex),
        b'f' => {
            // `3f`
            lex.bump(i + 1);
            Ok(Literal::Float(int_value as f64))
        }
        _ => {
            lex.bump(i);
            Ok(Literal::Int(int_value))
        }
    }
}

fn parse_float_with_fraction<'a>(
    int_part: i64,
    bytes: &[u8],
    start_i: usize,
    lex: &mut Lexer<'a, Token<'a>>,
) -> Result<Literal<'a>, LexicalError> {
    let mut i = start_i + 1;
    let mut frac_value: f64 = 0.0;
    let mut frac_digits = 0;

    while i < bytes.len() {
        match bytes[i] {
            b'_' => {
                i += 1;
                continue;
            }
            b'0'..=b'9' => {
                let digit = (bytes[i] - b'0') as f64;
                frac_value = frac_value * 10.0 + digit;
                frac_digits += 1;
                i += 1;
            }
            _ => break,
        }
    }

    let value = int_part as f64 + frac_value / 10f64.powi(frac_digits);

    if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
        return parse_float_with_exponent(value, bytes, i, lex);
    }

    if i < bytes.len() && bytes[i] == b'f' {
        i += 1;
    }

    if value.is_infinite() {
        return Err(LexicalError::FloatOverflow);
    }

    lex.bump(i);
    Ok(Literal::Float(value))
}

fn parse_float_with_exponent<'a>(
    base_value: f64,
    bytes: &[u8],
    start_i: usize,
    lex: &mut Lexer<'a, Token<'a>>,
) -> Result<Literal<'a>, LexicalError> {
    let mut i = start_i + 1;

    if i >= bytes.len() {
        return Err(LexicalError::MissingExponent);
    }

    let negative_exp = match bytes[i] {
        b'+' => {
            i += 1;
            false
        }
        b'-' => {
            i += 1;
            true
        }
        _ => false,
    };

    if i >= bytes.len() {
        return Err(LexicalError::MissingExponent);
    }

    let mut exp_value: i32 = 0;
    let mut has_exp_digits = false;

    while i < bytes.len() {
        match bytes[i] {
            b'_' => {
                i += 1;
                continue;
            }
            b'0'..=b'9' => {
                let digit = (bytes[i] - b'0') as i32;
                exp_value = exp_value
                    .checked_mul(10)
                    .and_then(|v| v.checked_add(digit))
                    .ok_or(LexicalError::ExponentOverflow)?;
                has_exp_digits = true;
                i += 1;
            }
            b'f' => {
                if !has_exp_digits {
                    return Err(LexicalError::MissingExponent);
                }
                i += 1;
                break;
            }
            _ => break,
        }
    }

    if !has_exp_digits {
        return Err(LexicalError::MissingExponent);
    }

    let exp = if negative_exp { -exp_value } else { exp_value };
    let value = base_value * 10f64.powi(exp);

    if value.is_infinite() {
        return Err(LexicalError::FloatOverflow);
    }

    lex.bump(i);
    Ok(Literal::Float(value))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::{
        error::LexicalError,
        tokens::{LexerExtras, Token},
    };
    use bumpalo::Bump;
    use logos::Logos;

    fn lex_number<'a>(arena: &'a Bump, input: &'a str) -> Result<Literal<'a>, LexicalError> {
        let mut lexer = Token::lexer_with_extras(input, LexerExtras { arena: &arena });

        match lexer.next().unwrap() {
            Ok(Token::Literal(n)) => Ok(n),
            Err(e) => Err(e),
            _ => panic!("Expected Literal token"),
        }
    }

    fn assert_eq<'a>(input: &'a str, res: Result<Literal<'a>, LexicalError>) {
        let arena = Bump::new();
        assert_eq!(lex_number(&arena, input), res);
    }

    fn assert_eq_int<'a>(input: &'a str, value: i64) {
        assert_eq(input, Ok(Literal::Int(value)));
    }

    fn assert_eq_float<'a>(input: &'a str, value: f64) {
        assert_eq(input, Ok(Literal::Float(value)));
    }

    // TODO more test cases

    #[test]
    fn test_integers() {
        assert_eq_int("0", 0);
        assert_eq_int("5", 5);
        assert_eq_int("42", 42);
        assert_eq_int("123456789", 123456789);
        assert_eq_int("5_000_000", 5000000);
        assert_eq_int("1_2_3", 123);
    }

    #[test]
    fn test_hex() {
        assert_eq_int("0x0", 0);
        assert_eq_int("0x7F", 127);
        assert_eq_int("0xFF", 255);
        assert_eq_int("0xABCD", 0xABCD);
        assert_eq_int("0xabcd", 0xabcd);
        assert_eq_int("0xAB_CD", 0xABCD);
        assert_eq_int("0X10", 16);
    }

    #[test]
    fn test_binary() {
        assert_eq_int("0b0", 0);
        assert_eq_int("0b1", 1);
        assert_eq_int("0b101010", 42);
        assert_eq_int("0b1010_1010", 170);
        assert_eq_int("0B11", 3);
    }

    #[test]
    fn test_octal() {
        assert_eq_int("0o0", 0);
        assert_eq_int("0o7", 7);
        assert_eq_int("0o123", 83);
        assert_eq_int("0o12_34", 668);
        assert_eq_int("0O10", 8);
    }

    #[test]
    fn test_floats() {
        assert_eq_float("3.12", 3.12);
        assert_eq_float("0.5", 0.5);
        assert_eq_float("8.", 8.0);
        assert_eq_float("3.f", 3.0);
        assert_eq_float("10f", 10.0);
        assert_eq_float("1_2.3_4", 12.34);
    }

    #[test]
    fn test_scientific() {
        assert_eq_float("1e10", 1e10);
        assert_eq_float("1E10", 1e10);
        assert_eq_float("135e12", 135e12);
        assert_eq_float("1e-5", 1e-5);
        assert_eq_float("2.5e3", 2500.0);
        assert_eq_float("1e+2", 100.0);
        assert_eq_float("1_0e1_0", 1e11);
        assert_eq_float("5e2f", 500.0);
    }

    #[test]
    fn test_errors() {
        assert_eq("0x", Err(LexicalError::NoDigitsAfterPrefix));
        assert_eq("0b", Err(LexicalError::NoDigitsAfterPrefix));
        assert_eq("0o", Err(LexicalError::NoDigitsAfterPrefix));

        assert_eq(
            "0b2",
            Err(LexicalError::InvalidDigit {
                digit: '2',
                base: 2,
                max: '1',
            }),
        );
        assert_eq(
            "0o8",
            Err(LexicalError::InvalidDigit {
                digit: '8',
                base: 8,
                max: '7',
            }),
        );

        assert_eq("1e", Err(LexicalError::MissingExponent));
        assert_eq("1e+", Err(LexicalError::MissingExponent));
        assert_eq("1e-", Err(LexicalError::MissingExponent));
    }
}
