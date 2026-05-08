use crate::syntax;
use crate::tokenizer::Token;
use Token::*;
use syntax::{Doc, Name, Statement, TypeKind};

pub type TokenSeq<'a> = &'a [(Token, &'a str)];

#[derive(Debug)]
pub enum Error<'a> {
    Syntax(syntax::Error),
    UnexpectedEndOfFile,
    UnexpectedToken(TokenSeq<'a>),
    UnexpectedTokenWanted(Token, TokenSeq<'a>),
    UnexpectedEndOfFileWanted(Token),
    UnexpectedEndOfFileWantedUppercaseIdentifier,
    UnexpectedTokenWantedUppercaseIdentifier(TokenSeq<'a>),
    UnexpectedEndOfFileParsingTypeKind,
    UnexpectedTokenParsingTypeKind(TokenSeq<'a>),
}

fn advance<'a>(seq: &mut TokenSeq<'a>) {
    if !seq.is_empty() {
        *seq = &seq[1..];
    }
}

/* Check for the next token if any. Generates EOF if out of tokens. */

static END_OF_FILE_TOKEN: (Token, &str) = (TkEOF, "");

fn peek_token<'a>(tokens: TokenSeq<'a>) -> &'a (Token, &'a str) {
    match tokens.first() {
        None => &END_OF_FILE_TOKEN,
        Some(token_and_string) => token_and_string,
    }
}

/* Require that the next token be the supplied token and consume it if successful. */

fn require_token<'a>(
    tokens: &mut TokenSeq<'a>,
    required_token: Token,
) -> Result<&'a str, Error<'a>> {
    let (peeked_token, peeked_text) = peek_token(tokens);
    if *peeked_token == required_token {
        advance(tokens);
        Ok(peeked_text)
    } else {
        Err(Error::UnexpectedTokenWanted(required_token, tokens))
    }
}

fn match_token<'a>(tokens: &mut TokenSeq<'a>, sought_token: Token) -> Option<&'a str> {
    let (peeked_token, peeked_text) = peek_token(tokens);
    if *peeked_token == sought_token {
        advance(tokens);
        return Some(peeked_text);
    };
    None
}

/* Require an uppercase identifier. */

fn require_upper_ident<'a>(tokens: &mut TokenSeq<'a>) -> Result<Name, Error<'a>> {
    match peek_token(tokens) {
        (TkUpperIdent, ident) => {
            advance(tokens);
            Ok(Name::new(ident))
        }
        (TkEOF, _) => Err(Error::UnexpectedEndOfFileWantedUppercaseIdentifier),
        _ => Err(Error::UnexpectedTokenWantedUppercaseIdentifier(tokens)),
    }
}

pub fn parse_doc<'a>(tokens: TokenSeq<'a>) -> Result<Doc, Error<'a>> {
    let mut statements = Vec::new();
    let mut remaining = tokens;

    loop {
        match peek_token(remaining) {
            (TkType, _) => {
                let statement = parse_type_decl(&mut remaining)?;
                statements.push(statement)
            }
            (TkEOF, _) => break,
            _ => return Err(Error::UnexpectedToken(remaining)),
        }
    }

    Ok(Doc { statements })
}

fn parse_type_decl<'a>(tokens: &mut TokenSeq<'a>) -> Result<Statement, Error<'a>> {
    let mut remaining: TokenSeq<'a> = tokens;
    let _ = require_token(&mut remaining, TkType)?;
    let type_name = require_upper_ident(&mut remaining)?;
    let type_kind = if match_token(&mut remaining, TkColon).is_some() {
        parse_type_kind(&mut remaining)?
    } else {
        syntax::TypeKind::base()
    };
    let statement =
        Statement::make_opaque_type_decl(type_name, type_kind).map_err(Error::Syntax)?;
    *tokens = remaining;
    Ok(statement)
}

/* Parse a type kind: TypeKind = "*" | TypeKind (-> TypeKind)* | "(" TypeKind ")"  */

fn parse_type_kind<'a>(tokens: &mut TokenSeq<'a>) -> Result<TypeKind, Error<'a>> {
    let mut remaining = *tokens;
    let lead = match peek_token(remaining) {
        (TkAsterisk, _) => {
            advance(&mut remaining);
            TypeKind::base()
        }
        (TkLeftParen, _) => {
            advance(&mut remaining);
            let sub_kind = parse_type_kind(&mut remaining)?;
            let _ = require_token(&mut remaining, TkRightParen)?;
            TypeKind::parens(sub_kind)
        }
        (TkEOF, _) => return Err(Error::UnexpectedEndOfFileParsingTypeKind),
        _ => return Err(Error::UnexpectedTokenParsingTypeKind(remaining)),
    };

    // If we have a light arrow, then we need to parse the result and build a function.

    /* Note: It is tempting to instead build this with a loop but but the function
    arrow is right-associative and a loop-based approach would require building a
    stack and then popping values back off of it to construct the eventual result.
    That stack would require less space than recursion, but it would be space on the
    heap which would carry with it costs in allocation and deallocation.  */

    if match_token(&mut remaining, TkLightArrow).is_some() {
        let result_type_kind = parse_type_kind(&mut remaining)?;
        *tokens = remaining;
        Ok(TypeKind::func(lead, result_type_kind))
    } else {
        *tokens = remaining;
        Ok(lead)
    }
}
