use std::rc::Rc;

#[derive(Clone, Debug)]
pub struct Name(Rc<str>);

impl Name {
    pub fn new(text: &str) -> Self {
        Self(text.into())
    }
}

/* Specific types of names. We might want to add phantoms to make these distinct. */

type VarName = Name;
type TypeVarName = Name;
type TypeName = Name;

/* Errors manipulating syntax elements. Generally sanity check errors. */

#[derive(Debug)]
pub enum Error {
    NotYetImplemented,
}

/* At the outer level we are going to parse into a document. It will consist of a sequence
of statements. */

#[derive(Debug)]
pub struct Doc {
    pub statements: Vec<Statement>,
}

/* Statements are either type declarations or value declarations. */

#[derive(Debug)]
pub enum Statement {
    TypeDecl {
        type_name: TypeName,
        opt_type_params: Option<Vec<TypeParam>>,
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
        opt_type_params: Option<Vec<TypeParam>>,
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

#[derive(Debug)]
pub enum TypeExpr {
    Parens(Box<TypeExpr>),
    Unit,
    TypeName(Name),
    TypeVar(Name),
    Func(Box<TypeExprFunc>),
    Apply(Box<TypeExprApply>),
    Pair(Box<TypeExprPair>),
    Alt(Box<TypeExprAlt>),
}

#[derive(Debug)]
pub struct TypeExprFunc {
    pub param_type_expr: TypeExpr,
    pub result_type_expr: TypeExpr,
}

#[derive(Debug)]
pub struct TypeExprApply {
    pub constructor_type_expr: TypeExpr,
    pub arg_type_expr: TypeExpr,
}

#[derive(Debug)]
pub struct TypeExprPair {
    first_type_expr: TypeExpr,
    second_type_expr: TypeExpr,
}

#[derive(Debug)]
pub struct TypeExprAlt {
    left_type_expr: TypeExpr,
    right_type_expr: TypeExpr,
}

impl TypeExpr {
    pub fn parens(sub_type_expr: TypeExpr) -> TypeExpr {
        TypeExpr::Parens(Box::new(sub_type_expr))
    }

    pub fn func(param_type_expr: TypeExpr, result_type_expr: TypeExpr) -> TypeExpr {
        TypeExpr::Func(Box::new(TypeExprFunc {
            param_type_expr,
            result_type_expr,
        }))
    }

    pub fn named(type_name: TypeName) -> TypeExpr {
        TypeExpr::TypeName(type_name)
    }

    pub fn var(type_var_name: TypeVarName) -> TypeExpr {
        TypeExpr::TypeVar(type_var_name)
    }

    pub fn apply(constructor_type_expr: TypeExpr, arg_type_expr: TypeExpr) -> TypeExpr {
        TypeExpr::Apply(Box::new(TypeExprApply {
            constructor_type_expr,
            arg_type_expr,
        }))
    }

    pub fn pair(first_type_expr: TypeExpr, second_type_expr: TypeExpr) -> TypeExpr {
        TypeExpr::Pair(Box::new(TypeExprPair {
            first_type_expr,
            second_type_expr,
        }))
    }

    pub fn unit() -> TypeExpr {
        TypeExpr::Unit
    }
}

/* A friendly version of the lambda calculus */

#[derive(Debug)]
pub enum Expr {
    Var(VarName),
    Const(TypeName),
    Apply(Box<ApplyExpr>),
    Let(Box<LetExpr>),
    Lambda(Box<LambdaExpr>),
    IfThenElse(Box<IfThenElseExpr>),
    Parens(Box<Expr>),
    Do(Box<Expr>),
}

#[derive(Debug)]
pub struct ApplyExpr {
    pub func_expr: Expr,
    pub arg_exprs: Vec<Expr>,
}

#[derive(Debug)]
pub struct LetExpr {
    pub var_name: VarName,
    pub def_expr: Expr,
    pub body_expr: Expr,
}

#[derive(Debug)]
pub struct LambdaExpr {
    pub param_names: Vec<VarName>,
    pub body_expr: Expr,
}

#[derive(Debug)]
pub struct IfThenElseExpr {
    pub branches: Vec<IfBranch>,
    pub else_expr: Expr,
}

#[derive(Debug)]
pub struct IfBranch {
    pub cond_expr: Expr,
    pub consequent_expr: Expr,
}

impl Expr {
    pub fn parens(sub_expr: Expr) -> Self {
        Self::Parens(sub_expr.into())
    }

    pub fn let_expr(var_name: VarName, def_expr: Expr, body_expr: Expr) -> Self {
        Self::Let(
            LetExpr {
                var_name,
                def_expr,
                body_expr,
            }
            .into(),
        )
    }

    pub fn lambda(param_names: Vec<VarName>, body_expr: Expr) -> Self {
        Self::Lambda(
            LambdaExpr {
                param_names,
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

    pub fn apply(func_expr: Expr, arg_exprs: Vec<Expr>) -> Self {
        Self::Apply(
            ApplyExpr {
                func_expr,
                arg_exprs,
            }
            .into(),
        )
    }

    pub fn if_then_else(branches: Vec<IfBranch>, else_expr: Expr) -> Self {
        Self::IfThenElse(
            IfThenElseExpr {
                branches,
                else_expr,
            }
            .into(),
        )
    }

    pub fn do_expr(body_expr: Expr) -> Self {
        Self::Do(body_expr.into())
    }
}
