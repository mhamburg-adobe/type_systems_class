use std::rc::Rc;

// FIXME: Add phantoms to names!

#[derive(Clone, Debug)]
pub struct Name(Rc<str>);

impl Name {
    pub fn new(text: &str) -> Self {
        Self(text.into())
    }
}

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
        type_name: Name,
        opt_type_params: Option<Vec<TypeParam>>,
        opt_type_kind: Option<TypeKind>,
        opt_type_def: Option<TypeDef>,
    },
}

pub struct TypeParam {
    pub param_name: Name,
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
    pub fn make_opaque_type_decl(
        type_name: Name,
        opt_type_params: Option<Vec<TypeParam>>,
        opt_type_kind: Option<TypeKind>,
    ) -> Result<Self, Error> {
        Ok(Self::TypeDecl {
            type_name,
            opt_type_params,
            opt_type_kind,
            opt_type_def: None,
        })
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

pub struct TypeExprFunc {
    pub param_type_expr: TypeExpr,
    pub result_type_expr: TypeExpr,
}

pub struct TypeExprApply {
    pub constructor_type_expr: TypeExpr,
    pub arg_type_expr: TypeExpr,
}

pub struct TypeExprPair {
    first_type_expr: TypeExpr,
    second_type_expr: TypeExpr,
}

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

    pub fn named(type_name: Name) -> TypeExpr {
        TypeExpr::TypeName(type_name)
    }

    pub fn var(type_var_name: Name) -> TypeExpr {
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
