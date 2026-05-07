#[derive(Debug)]
pub enum Error<'a> {
    UnexpectedCharacter(&'a str),
    ScanningIdent(&'a str),
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Token<'a> {
    TkEOF,
    TkLeftParen,
    TkRightParen,
    TkLowerIdent(&'a str),
    TkUpperIdent(&'a str),
    TkType,
}

use Token::*;

fn is_whitespace(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r')
}

fn scan_token(text: &str) -> Result<(Token<'_>, &str), Error<'_>> {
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

    match remaining.chars().next() {
        None => Ok((TkEOF, remaining)),
        Some(c) => match c {
            '(' => Ok((TkLeftParen, &remaining[1..])),
            ')' => Ok((TkRightParen, &remaining[1..])),
            _ => {
                if c.is_ascii_alphabetic() {
                    return scan_ident(remaining);
                }
                Err(Error::UnexpectedCharacter(remaining))
            }
        },
    }
}

fn scan_ident(text: &str) -> Result<(Token<'_>, &str), Error<'_>> {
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
        None => Err(Error::ScanningIdent(text)),
        Some(c) => {
            if c.is_ascii_lowercase() {
                let token = if ident == "type" {
                    TkType
                } else {
                    TkLowerIdent(ident)
                };
                Ok((token, remaining))
            } else if c.is_ascii_uppercase() {
                Ok((TkUpperIdent(ident), remaining))
            } else {
                Err(Error::ScanningIdent(text))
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

pub fn scan_tokens<'a>(text: &'a str, tokens: &mut Vec<Token<'a>>) -> Result<(), Error<'a>> {
    let mut remaining = text;
    loop {
        let (next_token, next_remaining) = scan_token(remaining)?;
        tokens.push(next_token);
        remaining = next_remaining;
        if next_token == TkEOF {
            return Ok(());
        }
    }
}
