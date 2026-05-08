use crate::syntax;
use crate::tokenizer;
use Token::*;
use syntax::{Doc, Name, Statement, TypeKind, TypeParam};
use tokenizer::{Token, TokenData};

pub type TokenSeq<'a> = &'a [TokenData<'a>];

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

fn advance<B>(seq: &mut &[B]) {
    if !seq.is_empty() {
        *seq = &seq[1..];
    }
}

/* Check for the next token if any. Generates EOF if out of tokens. */

fn peek_token_data<'a>(tokens: TokenSeq<'a>) -> &'a TokenData<'a> {
    match tokens.first() {
        None => &tokenizer::TOKEN_DATA_END_OF_FILE,
        Some(token_data) => token_data,
    }
}

fn peek_token(tokens: TokenSeq<'_>) -> Token {
    peek_token_data(tokens).token
}

/* Require that the next token be the supplied token and consume it if successful. */

fn require_token_data<'a>(
    tokens: &mut TokenSeq<'a>,
    required_token: Token,
) -> Result<&'a TokenData<'a>, Error<'a>> {
    let peeked_token_data = peek_token_data(tokens);
    if peeked_token_data.token == required_token {
        advance(tokens);
        Ok(peeked_token_data)
    } else {
        Err(Error::UnexpectedTokenWanted(required_token, tokens))
    }
}

fn require_token<'a>(tokens: &mut TokenSeq<'a>, required_token: Token) -> Result<(), Error<'a>> {
    let _ = require_token_data(tokens, required_token);
    Ok(())
}

fn match_token_data<'a>(
    tokens: &mut TokenSeq<'a>,
    sought_token: Token,
) -> Option<&'a TokenData<'a>> {
    let peeked_token_data = peek_token_data(tokens);
    if peeked_token_data.token == sought_token {
        advance(tokens);
        return Some(peeked_token_data);
    };
    None
}

fn match_token<'a>(tokens: &mut TokenSeq<'a>, sought_token: Token) -> bool {
    match_token_data(tokens, sought_token).is_some()
}

/* Require an uppercase identifier. */

fn require_upper_ident<'a>(tokens: &mut TokenSeq<'a>) -> Result<Name, Error<'a>> {
    let peeked_token_data = peek_token_data(tokens);
    match peeked_token_data.token {
        TkUpperIdent => {
            advance(tokens);
            Ok(Name::new(peeked_token_data.text))
        }
        TkEOF => Err(Error::UnexpectedEndOfFileWantedUppercaseIdentifier),
        _ => Err(Error::UnexpectedTokenWantedUppercaseIdentifier(tokens)),
    }
}

fn parse_opt_statement<'a>(tokens: &mut TokenSeq<'a>) -> Result<Option<Statement>, Error<'a>> {
    match peek_token(tokens) {
        TkType => {
            let statement = parse_type_decl(tokens)?;
            Ok(Some(statement))
        }
        _ => Ok(None),
    }
}

pub fn parse_doc<'a>(tokens: TokenSeq<'a>) -> Result<Doc, Error<'a>> {
    let mut statements = Vec::new();
    let mut remaining = tokens;

    parse_seq_to_vector(&mut remaining, parse_opt_statement, &mut statements)?;
    require_token(&mut remaining, TkEOF)?;

    Ok(Doc { statements })
}

fn parse_opt_type_param<'a>(_tokens: &mut TokenSeq<'a>) -> Result<Option<TypeParam>, Error<'a>> {
    Ok(None)
}

fn parse_seq_to_vector<Src, X, E>(
    input: &mut Src,
    parser: fn(&mut Src) -> Result<Option<X>, E>,
    vector: &mut Vec<X>,
) -> Result<(), E> {
    while let Some(x) = parser(input)? {
        vector.push(x)
    }
    Ok(())
}

fn parse_type_decl<'a>(tokens: &mut TokenSeq<'a>) -> Result<Statement, Error<'a>> {
    let mut remaining: TokenSeq<'a> = tokens;
    require_token(&mut remaining, TkType)?;
    let type_name = require_upper_ident(&mut remaining)?;
    let mut type_params = Vec::with_capacity(0);
    parse_seq_to_vector(&mut remaining, parse_opt_type_param, &mut type_params)?;
    let type_kind = if match_token(&mut remaining, TkColon) {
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
    let lead_type_kind = match peek_token(remaining) {
        TkAsterisk => {
            advance(&mut remaining);
            TypeKind::base()
        }
        TkLeftParen => {
            advance(&mut remaining);
            let sub_kind = parse_type_kind(&mut remaining)?;
            require_token(&mut remaining, TkRightParen)?;
            TypeKind::parens(sub_kind)
        }
        TkEOF => return Err(Error::UnexpectedEndOfFileParsingTypeKind),
        _ => return Err(Error::UnexpectedTokenParsingTypeKind(remaining)),
    };

    // If we have a light arrow, then we need to parse the result and build a function.

    /* Note: It is tempting to instead build this with a loop but but the function
    arrow is right-associative and a loop-based approach would require building a
    stack and then popping values back off of it to construct the eventual result.
    That stack would require less space than recursion, but it would be space on the
    heap which would carry with it costs in allocation and deallocation.  */

    if match_token(&mut remaining, TkLightArrow) {
        let result_type_kind = parse_type_kind(&mut remaining)?;
        *tokens = remaining;
        Ok(TypeKind::func(lead_type_kind, result_type_kind))
    } else {
        *tokens = remaining;
        Ok(lead_type_kind)
    }
}
