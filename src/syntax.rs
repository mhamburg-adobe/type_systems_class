use crate::names::{Name, TypeName, TypeVarName, ValueName};

/*

DEFERRED: The let syntax probably has nesting problems unless we recognize
expressions without lets as terminal to blocks.

    let x =
        let y = <expr1>;
        <expr2>; -- semicolon for end let x
    let z = <expr4>;

If we don't allow free-standing expressions in a block (which we currently don't),
then this problem goes away.

*/

/* We use a parenthesized syntax for a number of types in which we describe
unit, a single element wrapped in parentheses, or a tuple. */

pub trait Parenthesized: Sized + Clone {
    fn unit() -> Self;
    fn parens(sub: Self) -> Self;
    fn tuple(elements: &[Self]) -> Self;
}

/* At the outer level we are going to parse into a document. It will consist of a sequence
of statements. */

#[derive(Debug)]
pub struct Doc {
    pub statements: Box<[Statement]>,
}

/* Statements are either type declarations or value declarations. */

#[derive(Debug)]
pub enum Statement {
    TypeDecl {
        type_name: TypeName,
        opt_type_params: Option<Box<[TypeParam]>>,
        opt_type_kind: Option<TypeKind>,
        opt_type_def: Option<TypeDef>,
    },
    ValueDecl {
        value_name: ValueName,
        value_decl_case: ValueDeclCase,
    },
}

#[derive(Debug)]
pub enum ValueDeclCase {
    TypeAndDef { type_expr: TypeExpr, def_expr: Expr },
    TypeOnly { type_expr: TypeExpr },
    DefOnly { def_expr: Expr },
}

pub struct TypeParam {
    pub param_name: TypeVarName,
    pub opt_param_kind: Option<TypeKind>,
}

impl std::fmt::Debug for TypeParam {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> Result<(), std::fmt::Error> {
        match &self.opt_param_kind {
            Some(param_kind) => write!(f, "( {:#?} : {:#?} )", self.param_name.0, param_kind),
            None => write!(f, "{:#?}", self.param_name.0),
        }
    }
}

impl std::fmt::Display for TypeParam {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> Result<(), std::fmt::Error> {
        match &self.opt_param_kind {
            Some(param_kind) => write!(f, "( {:#?} : {:#?} )", self.param_name.0, param_kind),
            None => write!(f, "{:#?}", self.param_name.0),
        }
    }
}

#[derive(Clone)]
pub enum TypeKind {
    Base,
    Func(Box<TypeKindFunc>),
    Parens(Box<TypeKind>),
}

#[derive(Clone)]
pub struct TypeKindFunc {
    type_kind_arg: TypeKind,
    type_kind_result: TypeKind,
}

impl TypeKind {
    fn base() -> Self {
        TypeKind::Base
    }
    fn func(arg: Self, result: Self) -> Self {
        TypeKind::Func(Box::new(TypeKindFunc {
            type_kind_arg: arg,
            type_kind_result: result,
        }))
    }
    fn parens(sub_kind: Self) -> Self {
        TypeKind::Parens(Box::new(sub_kind))
    }
}

#[derive(Debug)]
pub enum TypeDef {}

impl Statement {
    fn opaque_type_decl(
        type_name: TypeName,
        opt_type_params: Option<Box<[TypeParam]>>,
        opt_type_kind: Option<TypeKind>,
    ) -> Self {
        Self::TypeDecl {
            type_name,
            opt_type_params,
            opt_type_kind,
            opt_type_def: None,
        }
    }

    fn value_with_type_and_def(value_name: ValueName, type_expr: TypeExpr, def_expr: Expr) -> Self {
        Self::ValueDecl {
            value_name,
            value_decl_case: ValueDeclCase::TypeAndDef {
                type_expr,
                def_expr,
            },
        }
    }

    fn value_with_type_only(value_name: ValueName, type_expr: TypeExpr) -> Self {
        Self::ValueDecl {
            value_name,
            value_decl_case: ValueDeclCase::TypeOnly { type_expr },
        }
    }

    fn value_with_def_only(value_name: ValueName, def_expr: Expr) -> Self {
        Self::ValueDecl {
            value_name,
            value_decl_case: ValueDeclCase::DefOnly { def_expr },
        }
    }
}

impl std::fmt::Display for TypeKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> Result<(), std::fmt::Error> {
        match self {
            Self::Base => write!(f, "*"),
            Self::Parens(sub_kind) => write!(f, "({})", sub_kind),
            Self::Func(kind_func) => {
                /* The data structure is more general than the parser, so we may need to force parentheses
                when displaying a value. */
                let needs_parens = matches!(kind_func.type_kind_arg, Self::Func(_));
                if needs_parens {
                    write!(
                        f,
                        "({}) -> {}",
                        kind_func.type_kind_arg, kind_func.type_kind_result
                    )
                } else {
                    write!(
                        f,
                        "{} -> {}",
                        kind_func.type_kind_arg, kind_func.type_kind_result
                    )
                }
            }
        }
    }
}

impl std::fmt::Debug for TypeKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> Result<(), std::fmt::Error> {
        std::fmt::Display::fmt(self, f)
    }
}

#[derive(Debug, Clone)]
pub enum TypeExpr {
    Unit,
    Parens(Box<TypeExpr>),
    Tuple(Box<[TypeExpr]>),
    Named(TypeName),
    Var(TypeVarName),
    Func(Box<TypeExprFunc>),
    Apply(Box<TypeExprApply>),
    ForAll(Box<TypeExprForAll>),
}

#[derive(Debug, Clone)]
pub struct TypeExprFunc {
    pub param_type_expr: TypeExpr,
    pub result_type_expr: TypeExpr,
}

#[derive(Debug, Clone)]
pub struct TypeExprApply {
    pub constructor_type_expr: TypeExpr,
    pub arg_type_exprs: Box<[TypeExpr]>,
}

#[derive(Debug, Clone)]
pub struct TypeExprForAll {
    pub type_vars: Box<[TypeVarName]>,
    pub sub_expr: TypeExpr,
}

impl Parenthesized for TypeExpr {
    fn unit() -> TypeExpr {
        TypeExpr::Unit
    }

    fn parens(sub_type_expr: TypeExpr) -> TypeExpr {
        TypeExpr::Parens(Box::new(sub_type_expr))
    }

    fn tuple(elements: &[TypeExpr]) -> TypeExpr {
        TypeExpr::Tuple(elements.into())
    }
}

impl TypeExpr {
    fn func(param_type_expr: TypeExpr, result_type_expr: TypeExpr) -> TypeExpr {
        TypeExpr::Func(Box::new(TypeExprFunc {
            param_type_expr,
            result_type_expr,
        }))
    }

    fn named(type_name: TypeName) -> TypeExpr {
        TypeExpr::Named(type_name)
    }

    fn var(type_var_name: TypeVarName) -> TypeExpr {
        TypeExpr::Var(type_var_name)
    }

    fn apply(constructor_type_expr: TypeExpr, arg_type_exprs: &[TypeExpr]) -> TypeExpr {
        TypeExpr::Apply(Box::new(TypeExprApply {
            constructor_type_expr,
            arg_type_exprs: arg_type_exprs.into(),
        }))
    }

    fn for_all(type_vars: &[TypeVarName], sub_expr: TypeExpr) -> Self {
        TypeExpr::ForAll(
            TypeExprForAll {
                type_vars: type_vars.into(),
                sub_expr,
            }
            .into(),
        )
    }
}

/* A friendly version of the lambda calculus */

#[derive(Debug, Clone)]
pub enum Expr {
    Var(ValueName),
    Const(TypeName),
    Apply(Box<ApplyExpr>),
    Unit,
    Parens(Box<Expr>),
    Tuple(Box<[Expr]>),
    Let(Box<LetExpr>),
    Lambda(Box<LambdaExpr>),
    IfThenElse(Box<IfThenElseExpr>),
    Do(Box<Expr>),
}

#[derive(Debug, Clone)]
pub struct ApplyExpr {
    pub func_expr: Expr,
    pub arg_exprs: Box<[Expr]>,
}

#[derive(Debug, Clone)]
pub struct LetExpr {
    pub pattern: Pattern,
    pub opt_type_expr: Option<TypeExpr>,
    pub def_expr: Expr,
    pub body_expr: Expr,
}

#[derive(Debug, Clone)]
pub struct LambdaExpr {
    pub first_param_pat: Pattern,
    pub extra_param_pats: Box<[Pattern]>,
    pub body_expr: Expr,
}

#[derive(Debug, Clone)]
pub struct IfThenElseExpr {
    pub branches: Box<[IfBranch]>,
    pub else_expr: Expr,
}

#[derive(Debug, Clone)]
pub struct IfBranch {
    pub cond_expr: Expr,
    pub consequent_expr: Expr,
}

impl Parenthesized for Expr {
    fn unit() -> Self {
        Self::Unit
    }

    fn parens(sub_expr: Expr) -> Self {
        Self::Parens(sub_expr.into())
    }

    fn tuple(elements: &[Expr]) -> Self {
        Self::Tuple(elements.into())
    }
}

impl Expr {
    fn let_expr(
        pattern: Pattern,
        opt_type_expr: Option<TypeExpr>,
        def_expr: Expr,
        body_expr: Expr,
    ) -> Self {
        Self::Let(
            LetExpr {
                pattern,
                opt_type_expr,
                def_expr,
                body_expr,
            }
            .into(),
        )
    }

    fn lambda(first_param_pat: Pattern, extra_param_pats: &[Pattern], body_expr: Expr) -> Self {
        Self::Lambda(
            LambdaExpr {
                first_param_pat,
                extra_param_pats: extra_param_pats.into(),
                body_expr,
            }
            .into(),
        )
    }

    fn var(var_name: ValueName) -> Self {
        Self::Var(var_name)
    }

    fn const_expr(type_name: TypeName) -> Self {
        Self::Const(type_name)
    }

    fn apply(func_expr: Expr, arg_exprs: &[Expr]) -> Self {
        Self::Apply(
            ApplyExpr {
                func_expr,
                arg_exprs: arg_exprs.into(),
            }
            .into(),
        )
    }

    fn if_then_else(branches: &[IfBranch], else_expr: Expr) -> Self {
        Self::IfThenElse(
            IfThenElseExpr {
                branches: branches.into(),
                else_expr,
            }
            .into(),
        )
    }

    fn do_expr(body_expr: Expr) -> Self {
        Self::Do(body_expr.into())
    }
}

#[derive(Debug, Clone)]
pub enum Pattern {
    Blank(ValueName),
    Var(ValueName),
    Unit,
    Parens(Box<Pattern>),
    Tuple(Box<[Pattern]>),
}

impl Parenthesized for Pattern {
    fn unit() -> Self {
        Self::Unit
    }

    fn parens(sub_pat: Pattern) -> Self {
        Self::Parens(sub_pat.into())
    }

    fn tuple(elements: &[Pattern]) -> Self {
        Self::Tuple(elements.into())
    }
}

impl Pattern {
    fn blank(name: ValueName) -> Self {
        Self::Blank(name)
    }

    fn var(var_name: ValueName) -> Self {
        Self::Var(var_name)
    }
}

use crate::syntax;
use crate::tokenizer;
use Token::*;
use tokenizer::{Token, TokenData};

#[derive(Clone, Copy)]
pub struct TokenSeq<'a>(&'a [TokenData<'a>]);

impl<'a> std::fmt::Display for TokenSeq<'a> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> Result<(), std::fmt::Error> {
        let mut is_first = true;
        self.0.iter().take(5).try_for_each(|token| {
            if is_first {
                is_first = false;
                write!(f, "{}", token.text)
            } else {
                write!(f, " {}", token.text)
            }
        })
    }
}

impl<'a> TokenSeq<'a> {
    fn advance(&mut self) {
        if !&self.0.is_empty() {
            self.0 = &self.0[1..];
        }
    }

    fn peek_token_data(&self) -> &'a TokenData<'a> {
        match self.0.first() {
            None => &tokenizer::TOKEN_DATA_END_OF_FILE,
            Some(token_data) => token_data,
        }
    }

    fn peek_token(&self) -> Token {
        self.peek_token_data().token
    }

    /* Require that the next token be the supplied token and consume it if successful. */

    fn require_token_data(
        &mut self,
        required_token: Token,
    ) -> Result<&'a TokenData<'a>, Error<'a>> {
        let peeked_token_data = self.peek_token_data();
        if peeked_token_data.token == required_token {
            self.advance();
            Ok(peeked_token_data)
        } else {
            Err(Error::UnexpectedTokenWanted(required_token, *self))
        }
    }

    /* The expect version just changes the error message. We use it for cases that should have
    been addressed through peeking. */

    fn expect_token_data(&mut self, expected_token: Token) -> Result<&'a TokenData<'a>, Error<'a>> {
        self.require_token_data(expected_token)
            .map_err(to_internal_error)
    }

    /* We can shorten the require and expect cases when we don't care about the token data. */

    fn require_token(&mut self, required_token: Token) -> Result<(), Error<'a>> {
        self.require_token_data(required_token).map(|_| ())
    }

    fn expect_token(&mut self, required_token: Token) -> Result<(), Error<'a>> {
        self.expect_token_data(required_token).map(|_| ())
    }

    /* Matching will move forward if we have the correct token and otherwise leave the token sequence
    unchanged. This leaves no failure cases. */

    fn match_token_data(&mut self, sought_token: Token) -> Option<&'a TokenData<'a>> {
        let peeked_token_data = self.peek_token_data();
        if peeked_token_data.token == sought_token {
            self.advance();
            return Some(peeked_token_data);
        };
        None
    }

    fn match_token(&mut self, sought_token: Token) -> bool {
        self.match_token_data(sought_token).is_some()
    }
}

pub enum Error<'a> {
    Internal(Box<Error<'a>>),
    UnexpectedTokenWanted(Token, TokenSeq<'a>),
    FailureParsingTypeName(TokenSeq<'a>),
    FailureParsingVariableName(TokenSeq<'a>),
    FailureParsingTypeVarName(TokenSeq<'a>),
    FailureParsingTypeKind(TokenSeq<'a>),
    FailureParsingExpr(TokenSeq<'a>),
    FailureParsingPattern(TokenSeq<'a>),
    FailureParsingTypeExpr(TokenSeq<'a>),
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

impl<'a> std::fmt::Display for Error<'a> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> Result<(), std::fmt::Error> {
        match self {
            Error::Internal(err) => write!(f, "Internal: {}", err),
            Error::UnexpectedTokenWanted(wanted_token, have_tokens) => write!(
                f,
                "Unexpected token. Wanted \"{}\". Have: \"{}\".",
                wanted_token, have_tokens
            ),
            Error::FailureParsingTypeName(token_seq) => {
                write!(f, "Failure parsing type name. Have: \"{}\".", token_seq)
            }
            Error::FailureParsingVariableName(token_seq) => write!(
                f,
                "Failure parsing a variable name. Have \"{}\".",
                token_seq
            ),
            Error::FailureParsingTypeVarName(token_seq) => write!(
                f,
                "Failure parsing a type variable name. Have \"{}\".",
                token_seq
            ),
            Error::FailureParsingTypeKind(token_seq) => {
                write!(f, "Failure parsing type kind. Have \"{}\".", token_seq)
            }
            Error::FailureParsingExpr(token_seq) => {
                write!(f, "Failure parsing expression. Have \"{}\".", token_seq)
            }
            Error::FailureParsingPattern(token_seq) => {
                write!(f, "Failure parsing a pattern. Have \"{}\".", token_seq)
            }
            Error::FailureParsingTypeExpr(token_seq) => write!(
                f,
                "Failure parsing a type expression. Have \"{}\".",
                token_seq
            ),
            Error::LetStatementInDefinition(token_seq) => write!(
                f,
                "Let statements are not allowed in definitions except within a do block. Have \"{}\".",
                token_seq
            ),
            Error::LetStatementInComputation(token_seq) => write!(
                f,
                "Let statements are not allowed in computations except within a do block. Have \"{}\".",
                token_seq
            ),
            Error::LetStatementInSelector(token_seq) => write!(
                f,
                "Let statements are not allowed in selector expressions. Have \"{}\".",
                token_seq
            ),
            Error::LambdaExpressionInSelector(token_seq) => write!(
                f,
                "Lambda expressions are not allowed as selector expressions. Have \"{}\".",
                token_seq
            ),
            Error::IfExpressionInSelector(token_seq) => write!(
                f,
                "If expressions are not allowed as selector expressions. Have \"{}\".",
                token_seq
            ),
            Error::DoExpressionInSelector(token_seq) => write!(
                f,
                "Do expressions are not allowed as selector expressions. Have \"{}\".",
                token_seq
            ),
            Error::LetStatementAsParameter(token_seq) => write!(
                f,
                "Let statements are not allowed as naked parameter expressions. Have \"{}\".",
                token_seq
            ),
            Error::LambdaExpressionAsParameter(token_seq) => write!(
                f,
                "Lambda expressions are not allowed as naked parameter expressions. Have \"{}\".",
                token_seq
            ),
            Error::IfExpressionAsParameter(token_seq) => write!(
                f,
                "If expressions are not allowed as naked parameter expressions. Have \"{}\".",
                token_seq
            ),
            Error::DoExpressionAsParameter(token_seq) => write!(
                f,
                "Do expressions are not allowed as naked parameter expressions. Have \"{}\".",
                token_seq
            ),
            Error::ValuesNeedTypesOrDefinitionsOrBoth(token_seq) => write!(
                f,
                "Values need types or definitions or both. Have \"{}\".",
                token_seq
            ),
        }
    }
}

impl<'a> std::fmt::Debug for Error<'a> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> Result<(), std::fmt::Error> {
        std::fmt::Display::fmt(self, f)
    }
}

fn to_internal_error<'a>(err: Error<'a>) -> Error<'a> {
    Error::Internal(Box::new(err))
}

/* Guarded parsing: Only updates the source sequence on success. */

fn parse_guarded<Src: Copy, F, X, E>(seq: &mut Src, parser: F) -> Result<X, E>
where
    F: FnOnce(&mut Src) -> Result<X, E>,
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

/* Match a statement if possible. */

fn match_statement<'a>(tokens: &mut TokenSeq<'a>) -> Result<Option<Statement>, Error<'a>> {
    match tokens.peek_token() {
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

pub fn parse_doc<'a>(outer_tokens: &'a [TokenData<'a>]) -> Result<Doc, Error<'a>> {
    let mut inner_tokens = TokenSeq(outer_tokens);
    let tokens = &mut inner_tokens;
    let mut statements = Vec::new();
    parse_seq_onto_vector(tokens, match_statement, &mut statements)?;
    tokens.require_token(TkEOF)?;
    Ok(Doc {
        statements: statements.into(),
    })
}

fn expect_type_decl<'a>(outer_tokens: &mut TokenSeq<'a>) -> Result<Statement, Error<'a>> {
    parse_guarded(outer_tokens, |tokens| {
        tokens.expect_token(TkType)?;

        // Type name
        let type_name = require_type_name(tokens)?;

        // Type parameters. The absence of type parameters means none were supplied.
        let opt_type_params = parse_seq_to_opt_slice(tokens, match_type_param)?;

        // Type kind if supplied
        let opt_type_kind = if tokens.match_token(TkColon) {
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
        tokens.expect_token(TkDef)?;

        // Value name
        let value_name = require_value_name(tokens)?;

        let opt_type_expr = if tokens.match_token(TkColon) {
            let type_expr = require_type_expr(tokens)?;
            Some(type_expr)
        } else {
            None
        };

        let opt_def_expr = if tokens.match_token(TkDefEquals) {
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
            (None, None) => Err(Error::ValuesNeedTypesOrDefinitionsOrBoth(*tokens)),
        }
    })
}

/* Parse a type kind: TypeKind = "*" | TypeKind (-> TypeKind)* | "(" TypeKind ")"  */

fn require_type_kind<'a>(outer_tokens: &mut TokenSeq<'a>) -> Result<TypeKind, Error<'a>> {
    parse_guarded(outer_tokens, |tokens| {
        let lead_type_kind = match tokens.peek_token() {
            TkAsterisk => {
                tokens.advance();
                TypeKind::base()
            }
            TkLeftParen => {
                tokens.advance();
                let sub_kind = require_type_kind(tokens)?;
                tokens.require_token(TkRightParen)?;
                TypeKind::parens(sub_kind)
            }
            _ => return Err(Error::FailureParsingTypeKind(*tokens)),
        };

        // If we have a light arrow, then we need to parse the result and build a function.

        /* Note: It is tempting to instead build this with a loop but but the function
        arrow is right-associative and a loop-based approach would require building a
        stack and then popping values back off of it to construct the eventual result.
        That stack would require less space than recursion, but it would be space on the
        heap which would carry with it costs in allocation and deallocation.  */

        if tokens.match_token(TkLightArrow) {
            let result_type_kind = require_type_kind(tokens)?;
            Ok(TypeKind::func(lead_type_kind, result_type_kind))
        } else {
            Ok(lead_type_kind)
        }
    })
}

fn match_type_param<'a>(tokens: &mut TokenSeq<'a>) -> Result<Option<TypeParam>, Error<'a>> {
    match tokens.peek_token() {
        TkLowerIdent => {
            let param_name = expect_type_var_name(tokens)?;
            Ok(Some(TypeParam {
                param_name,
                opt_param_kind: None,
            }))
        }

        TkLeftParen => parse_guarded(tokens, |tokens| {
            tokens.advance();
            let param_name = require_type_var_name(tokens)?;
            tokens.require_token(TkColon)?;
            let param_type_kind = require_type_kind(tokens)?;
            tokens.require_token(TkRightParen)?;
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
        let mut quantified_type_vars = Vec::new();
        if tokens.match_token(TkForAll) {
            while !tokens.match_token(TkPeriod) {
                let type_var = require_type_var_name(tokens)?;
                quantified_type_vars.push(type_var)
            }
        }
        let sub_expr = require_function_type_expr(tokens)?;
        if quantified_type_vars.is_empty() {
            Ok(sub_expr)
        } else {
            Ok(TypeExpr::for_all(&quantified_type_vars, sub_expr))
        }
    })
}

fn require_function_type_expr<'a>(outer_tokens: &mut TokenSeq<'a>) -> Result<TypeExpr, Error<'a>> {
    parse_guarded(outer_tokens, |tokens| {
        let leading_type_expr = require_term_type_expr(tokens)?;
        if tokens.match_token(TkLightArrow) {
            let result_type_expr = require_function_type_expr(tokens)?;
            let func_type_expr = TypeExpr::func(leading_type_expr, result_type_expr);
            Ok(func_type_expr)
        } else {
            Ok(leading_type_expr)
        }
    })
}

fn require_term_type_expr<'a>(outer_tokens: &mut TokenSeq<'a>) -> Result<TypeExpr, Error<'a>> {
    parse_guarded(outer_tokens, |tokens| match tokens.peek_token() {
        TkLeftParen => expect_parenthesized_type_expr(tokens),
        TkUpperIdent => {
            let type_name = expect_type_name(tokens)?;
            let named_type_expr = TypeExpr::named(type_name);
            apply_type_arguments(tokens, named_type_expr)
        }
        TkLowerIdent => {
            let type_var_name = expect_type_var_name(tokens)?;
            let type_var_expr = TypeExpr::var(type_var_name);
            apply_type_arguments(tokens, type_var_expr)
        }
        _ => Err(Error::FailureParsingTypeExpr(*tokens)),
    })
}

fn apply_type_arguments<'a>(
    outer_tokens: &mut TokenSeq<'a>,
    head_type_expr: TypeExpr,
) -> Result<TypeExpr, Error<'a>> {
    parse_guarded(outer_tokens, |tokens| {
        let mut arg_type_exprs = Vec::new();
        loop {
            match tokens.peek_token() {
                TkLeftParen => {
                    let arg_type_expr = expect_parenthesized_type_expr(tokens)?;
                    arg_type_exprs.push(arg_type_expr)
                }
                TkUpperIdent => {
                    let type_name = expect_type_name(tokens)?;
                    let named_type_expr = TypeExpr::named(type_name);
                    arg_type_exprs.push(named_type_expr)
                }
                TkLowerIdent => {
                    let type_var_name = expect_type_var_name(tokens)?;
                    let type_var_expr = TypeExpr::var(type_var_name);
                    arg_type_exprs.push(type_var_expr)
                }
                _ => break,
            }
        }
        if arg_type_exprs.is_empty() {
            Ok(head_type_expr)
        } else {
            Ok(TypeExpr::apply(head_type_expr, &arg_type_exprs))
        }
    })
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
    parse_guarded(outer, |tokens| match tokens.peek_token() {
        TkIf => match expr_level {
            ExprLevel::Block | ExprLevel::Definition | ExprLevel::Computation => {
                expect_if_expr(tokens)
            }
            ExprLevel::Selector => Err(Error::IfExpressionInSelector(*tokens)),
        },
        TkLambda => match expr_level {
            ExprLevel::Block | ExprLevel::Definition | ExprLevel::Computation => {
                expect_lambda_expr(tokens)
            }
            ExprLevel::Selector => Err(Error::LambdaExpressionInSelector(*tokens)),
        },
        TkDo => match expr_level {
            ExprLevel::Block | ExprLevel::Definition | ExprLevel::Computation => {
                expect_do_expr(tokens)
            }
            ExprLevel::Selector => Err(Error::DoExpressionInSelector(*tokens)),
        },
        TkLet => match expr_level {
            ExprLevel::Block => expect_let_expr(tokens),
            ExprLevel::Definition => Err(Error::LetStatementInDefinition(*tokens)),
            ExprLevel::Computation => Err(Error::LetStatementInComputation(*tokens)),
            ExprLevel::Selector => Err(Error::LetStatementInSelector(*tokens)),
        },
        TkLeftParen => expect_parenthesized_expr(tokens, expr_level.non_block()),
        TkLowerIdent => {
            let var_name = expect_value_name(tokens)?;
            let var_expr = Expr::var(var_name);
            parse_apply(tokens, expr_level.non_block(), var_expr)
        }
        TkConstant => expect_const_expr(tokens),
        _ => Err(Error::FailureParsingExpr(*tokens)),
    })
}

fn expect_const_expr<'a>(tokens: &mut TokenSeq<'a>) -> Result<Expr, Error<'a>> {
    tokens.expect_token(TkConstant)?;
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
    if let Some(token_data) = tokens.match_token_data(token) {
        Ok(Name::new(token_data.text))
    } else {
        Err(to_error(tokens))
    }
}

fn expect_name<'a, T>(tokens: &mut TokenSeq<'a>, token: Token) -> Result<Name<T>, Error<'a>> {
    require_name(tokens, token, |tks| {
        Error::Internal(Box::new(Error::UnexpectedTokenWanted(token, *tks)))
    })
}

fn require_type_name<'a>(tokens: &mut TokenSeq<'a>) -> Result<TypeName, Error<'a>> {
    require_name(tokens, TkUpperIdent, |tks| {
        Error::FailureParsingTypeName(*tks)
    })
}

fn expect_type_name<'a>(tokens: &mut TokenSeq<'a>) -> Result<TypeName, Error<'a>> {
    require_type_name(tokens).map_err(to_internal_error)
}

fn require_type_var_name<'a>(tokens: &mut TokenSeq<'a>) -> Result<TypeVarName, Error<'a>> {
    require_name(tokens, TkLowerIdent, |tks| {
        Error::FailureParsingTypeVarName(*tks)
    })
}

fn expect_type_var_name<'a>(tokens: &mut TokenSeq<'a>) -> Result<TypeVarName, Error<'a>> {
    require_type_var_name(tokens).map_err(to_internal_error)
}

fn require_value_name<'a>(tokens: &mut TokenSeq<'a>) -> Result<ValueName, Error<'a>> {
    require_name(tokens, TkLowerIdent, |tks| {
        Error::FailureParsingVariableName(*tks)
    })
}

fn expect_value_name<'a>(tokens: &mut TokenSeq<'a>) -> Result<ValueName, Error<'a>> {
    require_value_name(tokens).map_err(to_internal_error)
}

fn expect_parenthesized<'a, T: Parenthesized, F>(
    outer_tokens: &mut TokenSeq<'a>,
    require_element: F,
) -> Result<T, Error<'a>>
where
    F: Fn(&mut TokenSeq<'a>) -> Result<T, Error<'a>>,
{
    parse_guarded(outer_tokens, |inner_tokens| {
        inner_tokens.expect_token(TkLeftParen)?;

        if inner_tokens.match_token(TkRightParen) {
            return Ok(T::unit());
        }

        let first_element = require_element(inner_tokens)?;

        if inner_tokens.match_token(TkRightParen) {
            return Ok(T::parens(first_element));
        }

        let mut elements = Vec::with_capacity(2);

        elements.push(first_element);

        while inner_tokens.match_token(TkComma) {
            let next_element = require_element(inner_tokens)?;
            elements.push(next_element)
        }

        inner_tokens.require_token(TkRightParen)?;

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
        tokens.expect_token(TkLet)?;
        let pattern = require_pattern(tokens)?;
        let opt_type_expr = if tokens.match_token(TkColon) {
            let type_expr = require_type_expr(tokens)?;
            Some(type_expr)
        } else {
            None
        };
        tokens.require_token(TkDefEquals)?;
        let def_expr = require_let_def_expr(tokens)?;
        tokens.require_token(TkSemicolon)?;
        let body_expr = require_block_expr(tokens)?;
        Ok(Expr::let_expr(pattern, opt_type_expr, def_expr, body_expr))
    })
}

fn expect_do_expr<'a>(outer: &mut TokenSeq<'a>) -> Result<Expr, Error<'a>> {
    parse_guarded(outer, |tokens| {
        tokens.expect_token(TkDo)?;
        let body_expr = require_block_expr(tokens)?;
        tokens.require_token(TkEnd)?;
        Ok(Expr::do_expr(body_expr))
    })
}

fn expect_if_expr<'a>(outer: &mut TokenSeq<'a>) -> Result<Expr, Error<'a>> {
    parse_guarded(outer, |tokens| {
        tokens.expect_token(TkIf)?;
        let if_branch = require_if_branch(tokens)?;
        let mut branches = Vec::with_capacity(1);
        branches.push(if_branch);
        while tokens.match_token(TkElseIf) {
            let if_branch = require_if_branch(tokens)?;
            branches.push(if_branch);
        }
        tokens.require_token(TkElse)?;
        let else_expr = require_block_expr(tokens)?;
        tokens.require_token(TkEnd)?;
        Ok(Expr::if_then_else(&branches, else_expr))
    })
}

fn require_if_branch<'a>(tokens: &mut TokenSeq<'a>) -> Result<syntax::IfBranch, Error<'a>> {
    let cond_expr = require_selector_expr(tokens)?;
    tokens.require_token(TkThen)?;
    let consequent_expr = require_block_expr(tokens)?;
    Ok(syntax::IfBranch {
        cond_expr,
        consequent_expr,
    })
}

fn expect_lambda_expr<'a>(outer: &mut TokenSeq<'a>) -> Result<Expr, Error<'a>> {
    parse_guarded(outer, |tokens| {
        tokens.expect_token(TkLambda)?;
        let mut extra_param_pats = Vec::with_capacity(1);
        let first_param_pat = require_pattern(tokens)?;
        while tokens.peek_token() != TkHeavyArrow {
            let extra_param_pat = require_pattern(tokens)?;
            extra_param_pats.push(extra_param_pat)
        }
        tokens.require_token(TkHeavyArrow)?;
        let body_expr = require_block_expr(tokens)?;
        tokens.require_token(TkEnd)?;
        Ok(Expr::lambda(first_param_pat, &extra_param_pats, body_expr))
    })
}

/* Parse a pattern */

fn require_pattern<'a>(outer: &mut TokenSeq<'a>) -> Result<Pattern, Error<'a>> {
    parse_guarded(outer, |tokens| match tokens.peek_token() {
        TkUnderscoreIdent => {
            let name = expect_name(tokens, TkUnderscoreIdent)?;
            Ok(Pattern::blank(name))
        }
        TkLowerIdent => {
            let var_name = expect_value_name(tokens)?;
            Ok(Pattern::var(var_name))
        }
        TkLeftParen => expect_parenthesized(tokens, require_pattern),
        _ => Err(Error::FailureParsingPattern(*tokens)),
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
        match tokens.peek_token() {
            TkIf => return Err(Error::IfExpressionAsParameter(*tokens)),
            TkLambda => return Err(Error::LambdaExpressionAsParameter(*tokens)),
            TkDo => return Err(Error::DoExpressionAsParameter(*tokens)),
            TkLet => return Err(Error::LetStatementAsParameter(*tokens)),
            TkLeftParen => {
                let arg_expr = expect_parenthesized_expr(tokens, expr_level)?;
                arg_exprs.push(arg_expr);
                continue;
            }
            TkLowerIdent => {
                let var_name = expect_value_name(tokens)?;
                arg_exprs.push(Expr::var(var_name));
                continue;
            }
            TkConstant => {
                tokens.advance();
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
