use crate::names::*;
use crate::syntax;
use crate::tokenizer;
use Token::*;
use syntax::{Doc, Expr, Parenthesized, Pattern, Statement, TypeExpr, TypeKind, TypeParam};
use tokenizer::{Token, TokenData};

pub type TokenSeq<'a> = &'a [TokenData<'a>];

#[derive(Debug)]
pub enum Error<'a> {
    Syntax(syntax::Error),
    Internal(Box<Error<'a>>),
    UnexpectedTokenWanted(Token, TokenSeq<'a>),
    FailureParsingTypeName(TokenSeq<'a>),
    FailureParsingVariableName(TokenSeq<'a>),
    FailureParsingTypeVarName(TokenSeq<'a>),
    FailureParsingTypeKind(TokenSeq<'a>),
    FailureParsingExpr(TokenSeq<'a>),
    FailureParsingPattern(TokenSeq<'a>),
    FailureParsingTypeExpr(TokenSeq<'a>),
    TypeArgumentsDisallowed(TokenSeq<'a>),
    LetStatementInDefinition(TokenSeq<'a>),
    LetStatementInComputation(TokenSeq<'a>),
    LetStatementInSelector(TokenSeq<'a>),
    LambdaExpressionInSelector(TokenSeq<'a>),
    IfExpressionInSelector(TokenSeq<'a>),
    DoExpressionInSelector(TokenSeq<'a>),
    LetStatementAsParameter(TokenSeq<'a>),
    LambdaExpressionAsParameter(TokenSeq<'a>),
    IfExpressionAsParameter(TokenSeq<'a>),
    DoExpressionAsParameter(TokenSeq<'a>),
    ValuesNeedTypesOrDefinitionsOrBoth(TokenSeq<'a>),
}

fn to_internal_error<'a>(err: Error<'a>) -> Error<'a> {
    Error::Internal(Box::new(err))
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

/* Construct a new vector but wrap it in Option to distinguish
the empty case. */

fn parse_seq_to_opt_slice<Src, X, E>(
    input: &mut Src,
    match_element: fn(&mut Src) -> Result<Option<X>, E>,
) -> Result<Option<Box<[X]>>, E> {
    let mut vector = Vec::with_capacity(0);
    parse_seq_onto_vector(input, match_element, &mut vector)?;
    if vector.is_empty() {
        Ok(None)
    } else {
        Ok(Some(vector.into_boxed_slice()))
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

/* The expect version just changes the error message. We use it for cases that should have
been addressed through peeking. */

fn expect_token_data<'a>(
    tokens: &mut TokenSeq<'a>,
    expected_token: Token,
) -> Result<&'a TokenData<'a>, Error<'a>> {
    require_token_data(tokens, expected_token).map_err(to_internal_error)
}

/* We can shorten the require and expect cases when we don't care about the token data. */

fn require_token<'a>(tokens: &mut TokenSeq<'a>, required_token: Token) -> Result<(), Error<'a>> {
    let _ = require_token_data(tokens, required_token);
    Ok(())
}

fn expect_token<'a>(tokens: &mut TokenSeq<'a>, required_token: Token) -> Result<(), Error<'a>> {
    let _ = expect_token_data(tokens, required_token);
    Ok(())
}

/* Matching will move forward if we have the correct token and otherwise leave the token sequence
unchanged. This leaves no failure cases. */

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

/* Match a statement if possible. */

fn match_statement<'a>(tokens: &mut TokenSeq<'a>) -> Result<Option<Statement>, Error<'a>> {
    match peek_token(tokens) {
        TkType => {
            let statement = expect_type_decl(tokens)?;
            Ok(Some(statement))
        }
        TkDef => {
            let statement = expect_value_decl(tokens)?;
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
    Ok(Doc {
        statements: statements.into(),
    })
}

fn expect_type_decl<'a>(outer_tokens: &mut TokenSeq<'a>) -> Result<Statement, Error<'a>> {
    parse_guarded(outer_tokens, |tokens| {
        expect_token(tokens, TkType)?;

        // Type name
        let type_name = require_type_name(tokens)?;

        // Type parameters. The absence of type parameters means none were supplied.
        let opt_type_params = parse_seq_to_opt_slice(tokens, match_type_param)?;

        // Type kind if supplied
        let opt_type_kind = if match_token(tokens, TkColon) {
            let parsed = require_type_kind(tokens)?;
            Some(parsed)
        } else {
            None
        };

        Ok(Statement::opaque_type_decl(
            type_name,
            opt_type_params,
            opt_type_kind,
        ))
    })
}

fn expect_value_decl<'a>(outer_tokens: &mut TokenSeq<'a>) -> Result<Statement, Error<'a>> {
    parse_guarded(outer_tokens, |tokens| {
        expect_token(tokens, TkDef)?;

        // Value name
        let value_name = require_var_name(tokens)?;

        let opt_type_expr = if match_token(tokens, TkColon) {
            let type_expr = require_type_expr(tokens)?;
            Some(type_expr)
        } else {
            None
        };

        let opt_def_expr = if match_token(tokens, TkDefEquals) {
            let def_expr = require_block_expr(tokens)?;
            Some(def_expr)
        } else {
            None
        };

        match (opt_type_expr, opt_def_expr) {
            (Some(type_expr), Some(def_expr)) => Ok(Statement::value_with_type_and_def(
                value_name, type_expr, def_expr,
            )),
            (Some(type_expr), None) => Ok(Statement::value_with_type_only(value_name, type_expr)),
            (None, Some(def_expr)) => Ok(Statement::value_with_def_only(value_name, def_expr)),
            (None, None) => Err(Error::ValuesNeedTypesOrDefinitionsOrBoth(tokens)),
        }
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
            _ => return Err(Error::FailureParsingTypeKind(tokens)),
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
            let param_name = expect_type_var_name(tokens)?;
            Ok(Some(TypeParam {
                param_name,
                opt_param_kind: None,
            }))
        }

        TkLeftParen => parse_guarded(tokens, |tokens| {
            advance(tokens);
            let param_name = require_type_var_name(tokens)?;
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
        TkLeftParen => expect_parenthesized_type_expr(tokens),
        TkUpperIdent => {
            let type_name = expect_type_name(tokens)?;
            let named_type_expr = TypeExpr::named(type_name);
            apply_type_arguments(tokens, named_type_expr, allow_arguments)
        }
        TkLowerIdent => {
            let type_var_name = expect_type_var_name(tokens)?;
            let type_var_expr = TypeExpr::var(type_var_name);
            apply_type_arguments(tokens, type_var_expr, allow_arguments)
        }
        _ => Err(Error::FailureParsingTypeExpr(tokens)),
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
        let mut arg_type_exprs = Vec::new();
        // Accumulate the arguments if any
        while let Some(arg_type_expr) = match_simple_type_expr(tokens, false)? {
            arg_type_exprs.push(arg_type_expr)
        }
        if arg_type_exprs.is_empty() {
            Ok(head_type_expr)
        } else {
            Ok(TypeExpr::apply(head_type_expr, &arg_type_exprs))
        }
    } else if peek_simple_type_expr(tokens) {
        Err(Error::TypeArgumentsDisallowed(tokens))
    } else {
        Ok(head_type_expr)
    }
}

/* Unit, Parens, or Tuple */
fn expect_parenthesized_type_expr<'a>(tokens: &mut TokenSeq<'a>) -> Result<TypeExpr, Error<'a>> {
    expect_parenthesized(tokens, require_type_expr)
}

/* We parse expressions at particular levels to avoid ambiguity. */

#[derive(Copy, Clone)]
enum ExprLevel {
    Block,       // Allows let expressions
    Definition,  // Inside definition: No nested let expressions
    Computation, // Inside computation: No nested let expressions
    Selector,    // No let expressions, no control expressions
}

impl ExprLevel {
    /* Demote out of block status */
    fn non_block(&self) -> Self {
        match self {
            ExprLevel::Block => ExprLevel::Computation,
            _ => *self,
        }
    }
}

/* Parse a general expression. The level controls the overall restrictions on which
constructs we can expect. in_param designates when we are parsing a parameter for which
the restrictions are considerably tighter. */

fn require_expr<'a>(outer: &mut TokenSeq<'a>, expr_level: ExprLevel) -> Result<Expr, Error<'a>> {
    parse_guarded(outer, |tokens| match peek_token(tokens) {
        TkIf => match expr_level {
            ExprLevel::Block | ExprLevel::Definition | ExprLevel::Computation => {
                expect_if_expr(tokens)
            }
            ExprLevel::Selector => Err(Error::IfExpressionInSelector(tokens)),
        },
        TkLambda => match expr_level {
            ExprLevel::Block | ExprLevel::Definition | ExprLevel::Computation => {
                expect_lambda_expr(tokens)
            }
            ExprLevel::Selector => Err(Error::LambdaExpressionInSelector(tokens)),
        },
        TkDo => match expr_level {
            ExprLevel::Block | ExprLevel::Definition | ExprLevel::Computation => {
                expect_do_expr(tokens)
            }
            ExprLevel::Selector => Err(Error::IfExpressionInSelector(tokens)),
        },
        TkLet => match expr_level {
            ExprLevel::Block => expect_let_expr(tokens),
            ExprLevel::Definition => Err(Error::LetStatementInDefinition(tokens)),
            ExprLevel::Computation => Err(Error::LetStatementInComputation(tokens)),
            ExprLevel::Selector => Err(Error::LetStatementInSelector(tokens)),
        },
        TkLeftParen => expect_parenthesized_expr(tokens, expr_level.non_block()),
        TkLowerIdent => {
            let var_name = expect_var_name(tokens)?;
            let var_expr = Expr::var(var_name);
            parse_apply(tokens, expr_level.non_block(), var_expr)
        }
        TkConstant => expect_const_expr(tokens),
        _ => Err(Error::FailureParsingExpr(tokens)),
    })
}

fn expect_const_expr<'a>(tokens: &mut TokenSeq<'a>) -> Result<Expr, Error<'a>> {
    expect_token(tokens, TkConstant)?;
    let type_name = require_type_name(tokens)?;
    Ok(Expr::const_expr(type_name))
}

fn require_name<'a, T, F>(
    tokens: &mut TokenSeq<'a>,
    token: Token,
    to_error: F,
) -> Result<Name<T>, Error<'a>>
where
    F: Fn(&TokenSeq<'a>) -> Error<'a>,
{
    if let Some(token_data) = match_token_data(tokens, token) {
        Ok(Name::new(token_data.text))
    } else {
        Err(to_error(tokens))
    }
}

fn expect_name<'a, T>(tokens: &mut TokenSeq<'a>, token: Token) -> Result<Name<T>, Error<'a>> {
    require_name(tokens, token, |tks| {
        Error::Internal(Box::new(Error::UnexpectedTokenWanted(token, tks)))
    })
}

fn require_type_name<'a>(tokens: &mut TokenSeq<'a>) -> Result<TypeName, Error<'a>> {
    require_name(tokens, TkUpperIdent, |tks| {
        Error::FailureParsingTypeName(tks)
    })
}

fn expect_type_name<'a>(tokens: &mut TokenSeq<'a>) -> Result<TypeName, Error<'a>> {
    require_type_name(tokens).map_err(to_internal_error)
}

fn require_type_var_name<'a>(tokens: &mut TokenSeq<'a>) -> Result<TypeVarName, Error<'a>> {
    require_name(tokens, TkLowerIdent, |tks| {
        Error::FailureParsingTypeVarName(tks)
    })
}

fn expect_type_var_name<'a>(tokens: &mut TokenSeq<'a>) -> Result<TypeVarName, Error<'a>> {
    require_type_var_name(tokens).map_err(to_internal_error)
}

fn require_var_name<'a>(tokens: &mut TokenSeq<'a>) -> Result<VarName, Error<'a>> {
    require_name(tokens, TkLowerIdent, |tks| {
        Error::FailureParsingVariableName(tks)
    })
}

fn expect_var_name<'a>(tokens: &mut TokenSeq<'a>) -> Result<VarName, Error<'a>> {
    require_var_name(tokens).map_err(to_internal_error)
}

fn expect_parenthesized<'a, T: Parenthesized, F>(
    outer_tokens: &mut TokenSeq<'a>,
    require_element: F,
) -> Result<T, Error<'a>>
where
    F: Fn(&mut TokenSeq<'a>) -> Result<T, Error<'a>>,
{
    parse_guarded(outer_tokens, |inner_tokens| {
        expect_token(inner_tokens, TkLeftParen)?;

        if match_token(inner_tokens, TkRightParen) {
            return Ok(T::unit());
        }

        let first_element = require_element(inner_tokens)?;

        if match_token(inner_tokens, TkRightParen) {
            return Ok(T::parens(first_element));
        }

        let mut elements = Vec::with_capacity(2);

        elements.push(first_element);

        while match_token(inner_tokens, TkComma) {
            let next_element = require_element(inner_tokens)?;
            elements.push(next_element)
        }

        require_token(inner_tokens, TkRightParen)?;

        Ok(T::tuple(&elements))
    })
}

fn expect_parenthesized_expr<'a>(
    tokens: &mut TokenSeq<'a>,
    expr_level: ExprLevel,
) -> Result<Expr, Error<'a>> {
    expect_parenthesized(tokens, |tk| require_expr(tk, expr_level))
}

fn require_block_expr<'a>(tokens: &mut TokenSeq<'a>) -> Result<Expr, Error<'a>> {
    require_expr(tokens, ExprLevel::Block)
}

fn require_let_def_expr<'a>(tokens: &mut TokenSeq<'a>) -> Result<Expr, Error<'a>> {
    require_expr(tokens, ExprLevel::Definition)
}

fn require_selector_expr<'a>(tokens: &mut TokenSeq<'a>) -> Result<Expr, Error<'a>> {
    require_expr(tokens, ExprLevel::Selector)
}

fn expect_let_expr<'a>(outer: &mut TokenSeq<'a>) -> Result<Expr, Error<'a>> {
    parse_guarded(outer, |tokens| {
        expect_token(tokens, TkLet)?;
        let pattern = require_pattern(tokens)?;
        let opt_type_expr = if match_token(tokens, TkColon) {
            let type_expr = require_type_expr(tokens)?;
            Some(type_expr)
        } else {
            None
        };
        require_token(tokens, TkDefEquals)?;
        let def_expr = require_let_def_expr(tokens)?;
        require_token(tokens, TkSemicolon)?;
        let body_expr = require_block_expr(tokens)?;
        Ok(Expr::let_expr(pattern, opt_type_expr, def_expr, body_expr))
    })
}

fn expect_do_expr<'a>(outer: &mut TokenSeq<'a>) -> Result<Expr, Error<'a>> {
    parse_guarded(outer, |tokens| {
        expect_token(tokens, TkDo)?;
        let body_expr = require_block_expr(tokens)?;
        require_token(tokens, TkEnd)?;
        Ok(Expr::do_expr(body_expr))
    })
}

fn expect_if_expr<'a>(outer: &mut TokenSeq<'a>) -> Result<Expr, Error<'a>> {
    parse_guarded(outer, |tokens| {
        expect_token(tokens, TkIf)?;
        let if_branch = require_if_branch(tokens)?;
        let mut branches = Vec::with_capacity(1);
        branches.push(if_branch);
        while match_token(tokens, TkElseIf) {
            let if_branch = require_if_branch(tokens)?;
            branches.push(if_branch);
        }
        require_token(tokens, TkElse)?;
        let else_expr = require_block_expr(tokens)?;
        require_token(tokens, TkEnd)?;
        Ok(Expr::if_then_else(&branches, else_expr))
    })
}

fn require_if_branch<'a>(tokens: &mut TokenSeq<'a>) -> Result<syntax::IfBranch, Error<'a>> {
    let cond_expr = require_selector_expr(tokens)?;
    require_token(tokens, TkThen)?;
    let consequent_expr = require_block_expr(tokens)?;
    Ok(syntax::IfBranch {
        cond_expr,
        consequent_expr,
    })
}

fn expect_lambda_expr<'a>(outer: &mut TokenSeq<'a>) -> Result<Expr, Error<'a>> {
    parse_guarded(outer, |tokens| {
        expect_token(tokens, TkLambda)?;
        let mut param_names = Vec::with_capacity(1);
        let var_name = require_var_name(tokens)?;
        param_names.push(var_name);
        while peek_token(tokens) != TkHeavyArrow {
            let var_name = require_var_name(tokens)?;
            param_names.push(var_name)
        }
        require_token(tokens, TkHeavyArrow)?;
        let body_expr = require_block_expr(tokens)?;
        require_token(tokens, TkEnd)?;
        Ok(Expr::lambda(&param_names, body_expr))
    })
}

/* Parse a pattern */

fn require_pattern<'a>(outer: &mut TokenSeq<'a>) -> Result<Pattern, Error<'a>> {
    parse_guarded(outer, |tokens| match peek_token(tokens) {
        TkUnderscoreIdent => {
            let name = expect_name(tokens, TkUnderscoreIdent)?;
            Ok(Pattern::blank(name))
        }
        TkLowerIdent => {
            let var_name = expect_var_name(tokens)?;
            Ok(Pattern::var(var_name))
        }
        TkLeftParen => expect_parenthesized(tokens, require_pattern),
        _ => Err(Error::FailureParsingPattern(tokens)),
    })
}

/* Parse function parameters and accumulate them into an apply sequence. This keeps the
expression level unchanged but handles arguments non-recursively in the absence of parentheses
because we do not allow arguments to arguments. */

fn parse_apply<'a>(
    tokens: &mut TokenSeq<'a>,
    expr_level: ExprLevel,
    func_expr: Expr,
) -> Result<Expr, Error<'a>> {
    let mut arg_exprs = Vec::with_capacity(0);
    loop {
        match peek_token(tokens) {
            TkIf => return Err(Error::IfExpressionAsParameter(tokens)),
            TkLambda => return Err(Error::LambdaExpressionAsParameter(tokens)),
            TkDo => return Err(Error::DoExpressionAsParameter(tokens)),
            TkLet => return Err(Error::LetStatementAsParameter(tokens)),
            TkLeftParen => {
                let arg_expr = expect_parenthesized_expr(tokens, expr_level)?;
                arg_exprs.push(arg_expr);
                continue;
            }
            TkLowerIdent => {
                let var_name = expect_var_name(tokens)?;
                arg_exprs.push(Expr::var(var_name));
                continue;
            }
            TkConstant => {
                advance(tokens);
                let type_name = require_type_name(tokens)?;
                arg_exprs.push(Expr::const_expr(type_name));
                continue;
            }
            _ => break,
        }
    }
    if arg_exprs.is_empty() {
        Ok(func_expr)
    } else {
        Ok(Expr::apply(func_expr, &arg_exprs))
    }
}
