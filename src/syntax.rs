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
        params: Option<Vec<TypeParam>>,
        kind: TypeKind,
        def: TypeDef,
    },
}

#[derive(Debug)]
pub struct TypeParam {
    param_name: Name,
    param_kind: Option<TypeKind>,
}

#[derive(Debug, Clone)]
pub enum TypeKind {
    Base,
    Func(Rc<TypeKindFunc>),
}

#[derive(Debug)]
pub struct TypeKindFunc {
    type_kind_arg: TypeKind,
    type_kind_result: TypeKind,
}

impl TypeKind {
    pub fn base() -> Self {
        TypeKind::Base
    }
    pub fn func(arg: Self, result: Self) -> Self {
        TypeKind::Func(Rc::new(TypeKindFunc {
            type_kind_arg: arg,
            type_kind_result: result,
        }))
    }
}

#[derive(Debug)]
pub enum TypeDef {
    Opaque,
}

impl TypeKind {
    pub fn make_func(type_kind_arg: TypeKind, type_kind_result: TypeKind) -> Self {
        Self::Func(Rc::new(TypeKindFunc {
            type_kind_arg,
            type_kind_result,
        }))
    }
}

impl Statement {
    pub fn make_opaque_type_decl(type_name: Name, kind: TypeKind) -> Result<Self, Error> {
        Ok(Self::TypeDecl {
            type_name,
            params: None,
            kind,
            def: TypeDef::Opaque,
        })
    }
}
