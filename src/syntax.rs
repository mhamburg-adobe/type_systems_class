use crate::names::*;

/* Errors manipulating syntax elements. Generally sanity check errors. */

#[derive(Debug)]
pub enum Error {
    NotYetImplemented,
}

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
        value_name: VarName,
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
    pub fn base() -> Self {
        TypeKind::Base
    }
    pub fn func(arg: Self, result: Self) -> Self {
        TypeKind::Func(Box::new(TypeKindFunc {
            type_kind_arg: arg,
            type_kind_result: result,
        }))
    }
    pub fn parens(sub_kind: Self) -> Self {
        TypeKind::Parens(Box::new(sub_kind))
    }
}

#[derive(Debug)]
pub enum TypeDef {}

impl Statement {
    pub fn opaque_type_decl(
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

    pub fn value_with_type_and_def(
        value_name: VarName,
        type_expr: TypeExpr,
        def_expr: Expr,
    ) -> Self {
        Self::ValueDecl {
            value_name,
            value_decl_case: ValueDeclCase::TypeAndDef {
                type_expr,
                def_expr,
            },
        }
    }

    pub fn value_with_type_only(value_name: VarName, type_expr: TypeExpr) -> Self {
        Self::ValueDecl {
            value_name,
            value_decl_case: ValueDeclCase::TypeOnly { type_expr },
        }
    }

    pub fn value_with_def_only(value_name: VarName, def_expr: Expr) -> Self {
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
    pub fn func(param_type_expr: TypeExpr, result_type_expr: TypeExpr) -> TypeExpr {
        TypeExpr::Func(Box::new(TypeExprFunc {
            param_type_expr,
            result_type_expr,
        }))
    }

    pub fn named(type_name: TypeName) -> TypeExpr {
        TypeExpr::Named(type_name)
    }

    pub fn var(type_var_name: TypeVarName) -> TypeExpr {
        TypeExpr::Var(type_var_name)
    }

    pub fn apply(constructor_type_expr: TypeExpr, arg_type_exprs: &[TypeExpr]) -> TypeExpr {
        TypeExpr::Apply(Box::new(TypeExprApply {
            constructor_type_expr,
            arg_type_exprs: arg_type_exprs.into(),
        }))
    }
}

/* A friendly version of the lambda calculus */

#[derive(Debug, Clone)]
pub enum Expr {
    Var(VarName),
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
    pub param_names: Box<[VarName]>,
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
    pub fn let_expr(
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

    pub fn lambda(param_names: &[VarName], body_expr: Expr) -> Self {
        Self::Lambda(
            LambdaExpr {
                param_names: param_names.into(),
                body_expr,
            }
            .into(),
        )
    }

    pub fn var(var_name: VarName) -> Self {
        Self::Var(var_name)
    }

    pub fn const_expr(type_name: TypeName) -> Self {
        Self::Const(type_name)
    }

    pub fn apply(func_expr: Expr, arg_exprs: &[Expr]) -> Self {
        Self::Apply(
            ApplyExpr {
                func_expr,
                arg_exprs: arg_exprs.into(),
            }
            .into(),
        )
    }

    pub fn if_then_else(branches: &[IfBranch], else_expr: Expr) -> Self {
        Self::IfThenElse(
            IfThenElseExpr {
                branches: branches.into(),
                else_expr,
            }
            .into(),
        )
    }

    pub fn do_expr(body_expr: Expr) -> Self {
        Self::Do(body_expr.into())
    }
}

#[derive(Debug, Clone)]
pub enum Pattern {
    Blank(Name<Pattern>),
    Var(VarName),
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
    pub fn blank(name: Name<Pattern>) -> Self {
        Self::Blank(name)
    }

    pub fn var(var_name: VarName) -> Self {
        Self::Var(var_name)
    }
}
