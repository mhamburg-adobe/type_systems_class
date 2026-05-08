use std::rc::Rc;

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
