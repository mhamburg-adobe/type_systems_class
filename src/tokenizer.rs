#[derive(Debug)]
pub enum Error {
    UnexpectedCharacter(String),
    ScanningIdent(String),
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Token {
    TkEOF,
    TkLeftParen,
    TkRightParen,
    TkLowerIdent,
    TkUpperIdent,
    TkType,
    TkAsterisk,
    TkColon,
    TkLightArrow,
}

use Token::*;

fn is_whitespace(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r')
}

static PATTERNS: &[(Token, &str)] = &[
    (TkLeftParen, "("),
    (TkRightParen, ")"),
    (TkColon, ":"),
    (TkAsterisk, "*"),
    (TkLightArrow, "->"),
];

fn scan_token(text: &str) -> Result<(Token, &str, &str), Error> {
    let mut remaining = text;

    // Skip whitespace
    loop {
        match remaining.chars().next() {
            None => break,
            Some(c) => {
                if !is_whitespace(c) {
                    break;
                }
            }
        }
        remaining = &remaining[1..];
    }

    // Match the next token
    match remaining.chars().next() {
        Some(c) => {
            // Identifiers
            if c.is_ascii_alphabetic() {
                return scan_ident(remaining);
            }

            // Patterns (generally operators)
            for (token, pattern) in PATTERNS {
                if remaining.starts_with(pattern) {
                    let length = pattern.len();
                    return Ok((*token, &remaining[..length], &remaining[length..]));
                }
            }

            // No remaining options
            Err(Error::UnexpectedCharacter(remaining.into()))
        }
        None => Ok((TkEOF, "", remaining)),
    }
}

fn scan_ident(text: &str) -> Result<(Token, &str, &str), Error> {
    /* Scan the ident text. */
    let mut length = 0;
    let mut remaining = text;
    loop {
        match remaining.chars().next() {
            None => break,
            Some(c) => {
                if is_ident_char(c) {
                    length += 1;
                    remaining = &remaining[1..]
                } else {
                    break;
                }
            }
        }
    }

    /* Extract the ident. */
    let ident = &text[0..length];

    match ident.chars().next() {
        None => Err(Error::ScanningIdent(text.into())),
        Some(c) => {
            if c.is_ascii_lowercase() {
                let token = if ident == "type" {
                    TkType
                } else {
                    TkLowerIdent
                };
                Ok((token, ident, remaining))
            } else if c.is_ascii_uppercase() {
                Ok((TkUpperIdent, ident, remaining))
            } else {
                Err(Error::ScanningIdent(text.into()))
            }
        }
    }
}

fn is_ident_char(c: char) -> bool {
    if c.is_ascii_alphanumeric() {
        return true;
    }
    matches!(c, '_' | '\'')
}

pub fn scan_tokens<'a>(text: &'a str, tokens: &mut Vec<(Token, &'a str)>) -> Result<(), Error> {
    let mut remaining = text;
    loop {
        let (next_token, token_text, next_remaining) = scan_token(remaining)?;
        tokens.push((next_token, token_text));
        remaining = next_remaining;
        if next_token == TkEOF {
            return Ok(());
        }
    }
}
