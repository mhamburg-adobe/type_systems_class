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
    TkColon,
    TkComma,
    TkLowerIdent,
    TkUpperIdent,
    TkType,
    TkAsterisk,
    TkLightArrow,
}

use Token::*;

#[derive(Copy, Clone)]
pub struct TokenData<'a> {
    pub token: Token,
    pub text: &'a str,
}

impl<'a> TokenData<'a> {
    fn new(token: Token, text: &'a str) -> Self {
        Self { token, text }
    }
}

impl<'a> std::fmt::Debug for TokenData<'a> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> Result<(), std::fmt::Error> {
        write!(f, "( {:#?}, {:#?} )", self.token, self.text)
    }
}

pub static TOKEN_DATA_END_OF_FILE: TokenData<'static> = TokenData {
    token: TkEOF,
    text: "",
};

fn is_whitespace(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r')
}

static PATTERNS: &[(Token, &str)] = &[
    (TkLeftParen, "("),
    (TkRightParen, ")"),
    (TkColon, ":"),
    (TkComma, ","),
    (TkAsterisk, "*"),
    (TkLightArrow, "->"),
];

fn scan_token<'a>(text: &mut &'a str) -> Result<TokenData<'a>, Error> {
    let mut remaining = *text;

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
                let ident = scan_ident(&mut remaining)?;
                *text = remaining;
                return Ok(ident);
            }

            // Patterns (generally operators)
            for (token, pattern) in PATTERNS {
                if remaining.starts_with(pattern) {
                    let length = pattern.len();
                    *text = &remaining[length..];
                    return Ok(TokenData::new(*token, &remaining[..length]));
                }
            }

            // No remaining options
            Err(Error::UnexpectedCharacter(remaining.into()))
        }
        None => {
            *text = remaining;
            Ok(TOKEN_DATA_END_OF_FILE)
        }
    }
}

fn scan_ident<'a>(text: &mut &'a str) -> Result<TokenData<'a>, Error> {
    /* Scan the ident text. */
    let mut length = 0;
    let mut remaining = *text;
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
        None => Err(Error::ScanningIdent(String::from(*text))),
        Some(c) => {
            if c.is_ascii_lowercase() {
                let token = if ident == "type" {
                    TkType
                } else {
                    TkLowerIdent
                };
                *text = remaining;
                Ok(TokenData::new(token, ident))
            } else if c.is_ascii_uppercase() {
                *text = remaining;
                Ok(TokenData::new(TkUpperIdent, ident))
            } else {
                Err(Error::ScanningIdent(String::from(*text)))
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

pub fn scan_tokens<'a>(text: &'a str, tokens: &mut Vec<TokenData<'a>>) -> Result<(), Error> {
    let mut remaining = text;
    loop {
        let token_data = scan_token(&mut remaining)?;
        tokens.push(token_data);
        if token_data.token == TkEOF {
            return Ok(());
        }
    }
}
