use crate::syntax;
use crate::tokenizer::Token;
use Token::*;
use syntax::{Doc, Name, Statement, TypeKind};

pub type TokenSeq<'a> = &'a [(Token, &'a str)];

#[derive(Debug)]
pub enum Error<'a> {
    Syntax(syntax::Error),
    UnexpectedToken(TokenSeq<'a>),
    UnexpectedTokenWanted(Token, TokenSeq<'a>),
    UnexpectedEndOfFileWanted(Token),
    UnexpectedEndOfFileWantedUppercaseIdentifier,
    UnexpectedTokenWantedUppercaseIdentifier(TokenSeq<'a>),
}

pub fn parse_doc<'a>(tokens: &'a Vec<(Token, &'a str)>) -> Result<Doc, Error<'a>> {
    let mut statements = Vec::new();
    let mut remaining: TokenSeq<'a> = &tokens[..];

    loop {
        match remaining.first() {
            None => break,
            Some((token, _)) => match token {
                TkType => {
                    let statement = parse_type_decl(&mut remaining)?;
                    statements.push(statement)
                }
                TkEOF => break,
                _ => return Err(Error::UnexpectedToken(remaining)),
            },
        }
    }

    Ok(Doc { statements })
}

fn parse_type_decl<'a>(tokens: &mut TokenSeq<'a>) -> Result<Statement, Error<'a>> {
    let mut remaining: TokenSeq<'a> = tokens;
    let _ = require_token(&mut remaining, TkType)?;
    let type_name = require_upper_ident(&mut remaining)?;
    let statement =
        Statement::make_opaque_type_decl(type_name, TypeKind::Base).map_err(Error::Syntax)?;
    *tokens = remaining;
    Ok(statement)
}

/* Require that the next token be the supplied token and consume it if successful. */

fn require_token<'a>(tokens: &mut TokenSeq<'a>, required_token: Token) -> Result<Token, Error<'a>> {
    match tokens.first() {
        None => Err(Error::UnexpectedEndOfFileWanted(required_token)),
        Some((token, _)) => {
            if *token == required_token {
                *tokens = &tokens[1..];
                Ok(*token)
            } else {
                Err(Error::UnexpectedTokenWanted(required_token, tokens))
            }
        }
    }
}

/* Require an uppercase identifier. */

fn require_upper_ident<'a>(tokens: &mut TokenSeq<'a>) -> Result<Name, Error<'a>> {
    match tokens.first() {
        None => Err(Error::UnexpectedEndOfFileWantedUppercaseIdentifier),
        Some((TkUpperIdent, ident)) => {
            *tokens = &tokens[1..];
            Ok(Name::new(ident))
        }
        _ => Err(Error::UnexpectedTokenWantedUppercaseIdentifier(tokens)),
    }
}
