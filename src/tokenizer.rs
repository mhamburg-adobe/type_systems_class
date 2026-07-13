pub enum Error {
    UnexpectedCharacter(String),
    InternalScanningIdent(String),
}

// FIXME-MUST-IMPLEMENT: Better error formatting...

impl std::fmt::Debug for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> Result<(), std::fmt::Error> {
        match self {
            Error::UnexpectedCharacter(s) => write!(f, "Unexpectected character: {}", s),
            Error::InternalScanningIdent(s) => write!(f, "Internal error scanning ident: {}", s),
        }
    }
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Token {
    TkEOF,
    TkLeftParen,
    TkRightParen,
    TkColon,
    TkComma,
    TkAsterisk,
    TkLightArrow,
    TkHeavyArrow,
    TkSemicolon,
    TkPeriod,
    TkDefEquals,
    TkConstant,
    TkLowerIdent,
    TkUpperIdent,
    TkUnderscoreIdent,
    TkType,
    TkDef,
    TkEnd,
    TkLet,
    TkLambda,
    TkIf,
    TkThen,
    TkElseIf,
    TkElse,
    TkDo,
    TkForAll,
}

impl std::fmt::Display for Token {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> Result<(), std::fmt::Error> {
        match self {
            TkEOF => write!(f, "<end-of-file>"),
            TkLeftParen => write!(f, "\"(\""),
            TkRightParen => write!(f, "\")\""),
            TkColon => write!(f, "\":\""),
            TkComma => write!(f, "\",\""),
            TkAsterisk => write!(f, "\"*\""),
            TkLightArrow => write!(f, "\"->\""),
            TkHeavyArrow => write!(f, "\"=>\""),
            TkSemicolon => write!(f, "\";\""),
            TkPeriod => write!(f, "\".\""),
            TkDefEquals => write!(f, "\"=\""),
            TkConstant => write!(f, "\"#\""),
            TkLowerIdent => write!(f, "<identifier-beginning-with-lowercase>"),
            TkUpperIdent => write!(f, "<identifier-beginning-with-uppercase>"),
            TkUnderscoreIdent => write!(f, "<private_or-ignored-identifier>"),
            TkType => write!(f, "type"),
            TkDef => write!(f, "def"),
            TkEnd => write!(f, "end"),
            TkLet => write!(f, "let"),
            TkLambda => write!(f, "lam"),
            TkIf => write!(f, "if"),
            TkThen => write!(f, "then"),
            TkElseIf => write!(f, "elseif"),
            TkElse => write!(f, "else"),
            TkDo => write!(f, "do"),
            TkForAll => write!(f, "forall"),
        }
    }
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

impl<'a> std::fmt::Display for TokenData<'a> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> Result<(), std::fmt::Error> {
        write!(f, "{:#?}({:#?})", self.token, self.text)
    }
}

impl<'a> std::fmt::Debug for TokenData<'a> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> Result<(), std::fmt::Error> {
        std::fmt::Display::fmt(self, f)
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
    (TkHeavyArrow, "=>"),
    (TkSemicolon, ";"),
    (TkDefEquals, "="),
    (TkConstant, "#"),
    (TkPeriod, "."),
];

static KEYWORDS: &[(Token, &str)] = &[
    (TkEnd, "end"),
    (TkLet, "let"),
    (TkLambda, "lam"),
    (TkIf, "if"),
    (TkThen, "then"),
    (TkElseIf, "elsif"),
    (TkElse, "else"),
    (TkDo, "do"),
    (TkType, "type"),
    (TkDef, "def"),
    (TkForAll, "forall"),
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
            if is_leading_ident_char(c) {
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

    /* Determine the type based on the first character. */
    match ident.chars().next() {
        None => Err(Error::InternalScanningIdent(String::from(*text))),
        Some(c) => {
            if c.is_ascii_lowercase() {
                *text = remaining;
                for (keyword_token, keyword_text) in KEYWORDS {
                    if *keyword_text == ident {
                        return Ok(TokenData::new(*keyword_token, ident));
                    }
                }
                Ok(TokenData::new(TkLowerIdent, ident))
            } else if c.is_ascii_uppercase() {
                *text = remaining;
                Ok(TokenData::new(TkUpperIdent, ident))
            } else if c == '_' {
                *text = remaining;
                Ok(TokenData::new(TkUnderscoreIdent, ident))
            } else {
                Err(Error::InternalScanningIdent(String::from(*text)))
            }
        }
    }
}

/* Character in any position in an identifier. */
fn is_ident_char(c: char) -> bool {
    if c.is_ascii_alphanumeric() {
        return true;
    }
    matches!(c, '_' | '\'')
}

/* First character in an identifier */
fn is_leading_ident_char(c: char) -> bool {
    if c.is_ascii_alphanumeric() {
        return true;
    }
    matches!(c, '_')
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
