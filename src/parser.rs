use crate::syntax;
use crate::tokenizer;
use Token::*;
use syntax::{Doc, Name, Statement, TypeExpr, TypeKind, TypeParam};
use tokenizer::{Token, TokenData};

pub type TokenSeq<'a> = &'a [TokenData<'a>];

#[derive(Debug)]
pub enum Error<'a> {
    Syntax(syntax::Error),
    NotYetImplemented,
    UnexpectedEndOfFile,
    UnexpectedToken(TokenSeq<'a>),
    UnexpectedTokenWanted(Token, TokenSeq<'a>),
    UnexpectedEndOfFileWanted(Token),
    UnexpectedEndOfFileWantedUppercaseIdentifier,
    UnexpectedTokenWantedUppercaseIdentifier(TokenSeq<'a>),
    UnexpectedEndOfFileWantedLowercaseIdentifier,
    UnexpectedTokenWantedLowercaseIdentifier(TokenSeq<'a>),
    UnexpectedEndOfFileParsingTypeKind,
    UnexpectedTokenParsingTypeKind(TokenSeq<'a>),
    TypeArgumentsDisallowed(TokenSeq<'a>),
    ExpectedSimpleTypeExpr(TokenSeq<'a>),
}

fn advance<B>(seq: &mut &[B]) {
    if !seq.is_empty() {
        *seq = &seq[1..];
    }
}

/* Guarded parsing: Only updates the source sequence on success. */

fn parse_guarded<Src: Copy, F, X, E>(seq: &mut Src, parser: F) -> Result<X, E>
where
    F: Fn(&mut Src) -> Result<X, E>,
{
    let mut local = *seq;
    let x = parser(&mut local)?;
    *seq = local;
    Ok(x)
}

/* Parse sequences to vectors */

/* Append to an existing vector. */

fn parse_seq_onto_vector<Src, X, E>(
    input: &mut Src,
    match_element: fn(&mut Src) -> Result<Option<X>, E>,
    vector: &mut Vec<X>,
) -> Result<(), E> {
    while let Some(x) = match_element(input)? {
        vector.push(x)
    }
    Ok(())
}

/* Construct a new vector. */

fn parse_seq_to_vector<Src, X, E>(
    input: &mut Src,
    match_element: fn(&mut Src) -> Result<Option<X>, E>,
) -> Result<Vec<X>, E> {
    let mut vector = Vec::with_capacity(0);
    parse_seq_onto_vector(input, match_element, &mut vector)?;
    vector.shrink_to_fit();
    Ok(vector)
}

/* Construct a new vector but wrap it in Option to distinguish
the empty case. */

fn parse_seq_to_opt_vector<Src, X, E>(
    input: &mut Src,
    match_element: fn(&mut Src) -> Result<Option<X>, E>,
) -> Result<Option<Vec<X>>, E> {
    let mut vector = Vec::with_capacity(0);
    parse_seq_onto_vector(input, match_element, &mut vector)?;
    if vector.is_empty() {
        Ok(None)
    } else {
        vector.shrink_to_fit();
        Ok(Some(vector))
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

/* Require a lowercase identifier. */

fn require_lower_ident<'a>(tokens: &mut TokenSeq<'a>) -> Result<Name, Error<'a>> {
    let peeked_token_data = peek_token_data(tokens);
    match peeked_token_data.token {
        TkLowerIdent => {
            advance(tokens);
            Ok(Name::new(peeked_token_data.text))
        }
        TkEOF => Err(Error::UnexpectedEndOfFileWantedLowercaseIdentifier),
        _ => Err(Error::UnexpectedTokenWantedLowercaseIdentifier(tokens)),
    }
}

fn match_statement<'a>(tokens: &mut TokenSeq<'a>) -> Result<Option<Statement>, Error<'a>> {
    match peek_token(tokens) {
        TkType => {
            let statement = require_type_decl(tokens)?;
            Ok(Some(statement))
        }
        _ => Ok(None),
    }
}

pub fn parse_doc<'a>(outer_tokens: TokenSeq<'a>) -> Result<Doc, Error<'a>> {
    let mut inner_tokens = outer_tokens;
    let tokens = &mut inner_tokens;
    let mut statements = Vec::new();
    parse_seq_onto_vector(tokens, match_statement, &mut statements)?;
    require_token(tokens, TkEOF)?;
    Ok(Doc { statements })
}

fn require_type_decl<'a>(outer_tokens: &mut TokenSeq<'a>) -> Result<Statement, Error<'a>> {
    parse_guarded(outer_tokens, |tokens| {
        require_token(tokens, TkType)?;

        // Type name
        let type_name = require_upper_ident(tokens)?;

        // Type parameters. The absence of type parameters means none were supplied.
        let opt_type_params = parse_seq_to_opt_vector(tokens, match_type_param)?;

        // Type kind if supplied
        let opt_type_kind = if match_token(tokens, TkColon) {
            let parsed = require_type_kind(tokens)?;
            Some(parsed)
        } else {
            None
        };

        let statement = Statement::make_opaque_type_decl(type_name, opt_type_params, opt_type_kind)
            .map_err(Error::Syntax)?;
        Ok(statement)
    })
}

/* Parse a type kind: TypeKind = "*" | TypeKind (-> TypeKind)* | "(" TypeKind ")"  */

fn require_type_kind<'a>(outer_tokens: &mut TokenSeq<'a>) -> Result<TypeKind, Error<'a>> {
    parse_guarded(outer_tokens, |tokens| {
        let lead_type_kind = match peek_token(tokens) {
            TkAsterisk => {
                advance(tokens);
                TypeKind::base()
            }
            TkLeftParen => {
                advance(tokens);
                let sub_kind = require_type_kind(tokens)?;
                require_token(tokens, TkRightParen)?;
                TypeKind::parens(sub_kind)
            }
            TkEOF => return Err(Error::UnexpectedEndOfFileParsingTypeKind),
            _ => return Err(Error::UnexpectedTokenParsingTypeKind(tokens)),
        };

        // If we have a light arrow, then we need to parse the result and build a function.

        /* Note: It is tempting to instead build this with a loop but but the function
        arrow is right-associative and a loop-based approach would require building a
        stack and then popping values back off of it to construct the eventual result.
        That stack would require less space than recursion, but it would be space on the
        heap which would carry with it costs in allocation and deallocation.  */

        if match_token(tokens, TkLightArrow) {
            let result_type_kind = require_type_kind(tokens)?;
            Ok(TypeKind::func(lead_type_kind, result_type_kind))
        } else {
            Ok(lead_type_kind)
        }
    })
}

fn match_type_param<'a>(tokens: &mut TokenSeq<'a>) -> Result<Option<TypeParam>, Error<'a>> {
    match peek_token(tokens) {
        TkLowerIdent => {
            let param_name = require_lower_ident(tokens)?;
            Ok(Some(TypeParam {
                param_name,
                opt_param_kind: None,
            }))
        }

        TkLeftParen => parse_guarded(tokens, |tokens| {
            require_token(tokens, TkLeftParen)?;
            let param_name = require_lower_ident(tokens)?;
            require_token(tokens, TkColon)?;
            let param_type_kind = require_type_kind(tokens)?;
            require_token(tokens, TkRightParen)?;
            Ok(Some(TypeParam {
                param_name,
                opt_param_kind: Some(param_type_kind),
            }))
        }),

        _ => Ok(None),
    }
}

// The top level of type expression matching is based on recognizing function application.

fn require_type_expr<'a>(outer_tokens: &mut TokenSeq<'a>) -> Result<TypeExpr, Error<'a>> {
    parse_guarded(outer_tokens, |tokens| {
        let leading_type_expr = require_simple_type_expr(tokens, true)?;
        /*  Recursive because the function arrow is right associative. */
        if match_token(tokens, TkLightArrow) {
            let result_type_expr = require_type_expr(tokens)?;
            let func_type_expr = TypeExpr::func(leading_type_expr, result_type_expr);
            Ok(func_type_expr)
        } else {
            Ok(leading_type_expr)
        }
    })
}

fn require_simple_type_expr<'a>(
    outer_tokens: &mut TokenSeq<'a>,
    allow_arguments: bool,
) -> Result<TypeExpr, Error<'a>> {
    parse_guarded(outer_tokens, |tokens| match peek_token(tokens) {
        TkLeftParen => require_parenthesized_type_expr(tokens),
        TkUpperIdent => {
            let type_name = require_upper_ident(tokens)?;
            let named_type_expr = TypeExpr::named(type_name);
            apply_type_arguments(tokens, named_type_expr, allow_arguments)
        }
        TkLowerIdent => {
            let type_var_name = require_lower_ident(tokens)?;
            let type_var_expr = TypeExpr::var(type_var_name);
            apply_type_arguments(tokens, type_var_expr, allow_arguments)
        }
        _ => Err(Error::ExpectedSimpleTypeExpr(tokens)),
    })
}

fn peek_simple_type_expr(tokens: TokenSeq<'_>) -> bool {
    matches!(
        peek_token(tokens),
        TkLeftParen | TkUpperIdent | TkLowerIdent
    )
}

fn match_simple_type_expr<'a>(
    tokens: &mut TokenSeq<'a>,
    allow_arguments: bool,
) -> Result<Option<TypeExpr>, Error<'a>> {
    if peek_simple_type_expr(tokens) {
        require_simple_type_expr(tokens, allow_arguments).map(Some)
    } else {
        Ok(None)
    }
}

/* Apply type arguments if any and allowed to a head type constructor. */

fn apply_type_arguments<'a>(
    tokens: &mut TokenSeq<'a>,
    head_type_expr: TypeExpr,
    allow_arguments: bool,
) -> Result<TypeExpr, Error<'a>> {
    if allow_arguments {
        let mut result_type_expr = head_type_expr;
        // Left-associative so we can just use a loop.
        while let Some(arg_type_expr) = match_simple_type_expr(tokens, false)? {
            result_type_expr = TypeExpr::apply(result_type_expr, arg_type_expr)
        }
        Ok(result_type_expr)
    } else if peek_simple_type_expr(tokens) {
        Err(Error::TypeArgumentsDisallowed(tokens))
    } else {
        Ok(head_type_expr)
    }
}

/* Unit, Parens, or Pair */
fn require_parenthesized_type_expr<'a>(outer: &mut TokenSeq<'a>) -> Result<TypeExpr, Error<'a>> {
    parse_guarded(outer, |tokens| {
        require_token(tokens, TkLeftParen)?;

        if match_token(tokens, TkRightParen) {
            return Ok(TypeExpr::unit());
        }

        let first_type_expr = require_type_expr(tokens)?;

        if match_token(tokens, TkRightParen) {
            return Ok(TypeExpr::parens(first_type_expr));
        }

        require_token(tokens, TkComma)?;

        let second_type_expr = require_type_expr(tokens)?;

        require_token(tokens, TkRightParen)?;

        Ok(TypeExpr::pair(first_type_expr, second_type_expr))
    })
}
