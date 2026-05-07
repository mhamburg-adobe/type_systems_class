use crate::syntax;
use crate::tokenizer::Token;
use Token::*;
use syntax::{Doc, Name, Statement, TypeKind};

#[derive(Debug)]
pub enum Error<'a> {
    NotYetImplemented,
    Syntax(syntax::Error),
    UnexpectedToken(&'a [Token<'a>]),
    UnexpectedTokenWanted(Token<'a>, &'a [Token<'a>]),
    UnexpectedEndOfFileWanted(Token<'a>),
    UnexpectedEndOfFileWantedUppercaseIdentifier,
    UnexpectedTokenWantedUppercaseIdentifier(&'a [Token<'a>]),
}

pub fn parse_doc<'a>(tokens: &'a [Token<'a>]) -> Result<Doc, Error<'a>> {
    let mut statements = Vec::new();
    let mut remaining = tokens;

    loop {
        match remaining.first() {
            None => break,
            Some(token) => match token {
                TkType => {
                    let (statement, next_remaining) = parse_type_decl(remaining)?;
                    statements.push(statement);
                    remaining = next_remaining
                }
                TkEOF => break,
                _ => return Err(Error::UnexpectedToken(remaining)),
            },
        }
    }

    Ok(Doc { statements })
}

fn parse_type_decl<'a>(tokens: &'a [Token<'a>]) -> Result<(Statement, &'a [Token<'a>]), Error<'a>> {
    let mut remaining = require_token(tokens, TkType)?;
    let (type_name, remaining) = require_upper_ident(remaining)?;
    let statement =
        Statement::make_opaque_type_decl(type_name, TypeKind::Base).map_err(Error::Syntax)?;
    Ok((statement, remaining))
}

/* Require that the next token be the supplied token and consume it if successful. */

fn require_token<'a>(
    tokens: &'a [Token<'a>],
    required_token: Token<'a>,
) -> Result<&'a [Token<'a>], Error<'a>> {
    match tokens.first() {
        None => Err(Error::UnexpectedEndOfFileWanted(required_token)),
        Some(token) => {
            if *token == required_token {
                Ok(&tokens[1..])
            } else {
                Err(Error::UnexpectedTokenWanted(required_token, tokens))
            }
        }
    }
}

/* Require an uppercase identifier. */

fn require_upper_ident<'a>(tokens: &'a [Token<'a>]) -> Result<(Name, &'a [Token<'a>]), Error<'a>> {
    match tokens.first() {
        None => Err(Error::UnexpectedEndOfFileWantedUppercaseIdentifier),
        Some(TkUpperIdent(ident)) => Ok((Name::new(ident), &tokens[1..])),
        _ => Err(Error::UnexpectedTokenWantedUppercaseIdentifier(tokens)),
    }
}
