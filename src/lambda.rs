/* Lambda calculus (curried) expressions. This also covers internalized type expressions. */

use crate::names;
use crate::syntax;
use crate::type_expr::TypeExpr;
use std::rc::Rc;

pub type LocalName = names::Name<LocalNamePhantom>;
pub type GlobalName = names::Name<GlobalNamePhantom>;

pub struct LocalNamePhantom {}
pub struct GlobalNamePhantom {}

/* We can construct local names from value names and convert local names back to value names. */

impl LocalName {
    pub fn from_value_name(value_name: &syntax::ValueName) -> Self {
        Self::new_from_rc(value_name.0.clone())
    }

    pub fn as_value_name(&self) -> syntax::ValueName {
        syntax::ValueName::new_from_rc(self.0.clone())
    }
}

/* We can construct global names from value names. We can convert global
names to local names for use in checking recursive definitions. */

impl GlobalName {
    pub fn from_value_name(value_name: &syntax::ValueName) -> Self {
        Self::new_from_rc(value_name.0.clone())
    }

    pub fn as_local_name(&self) -> LocalName {
        LocalName::new_from_rc(self.0.clone())
    }
}

/* For types and type variables, we just use the types defined in syntax. */

use syntax::TypeName;
use syntax::TypeVarName;

#[derive(Debug, Clone)]
pub enum Expr {
    Local(LocalName),
    Const(TypeName),
    Global(GlobalName, Rc<TypeDecl>),
    Apply(Box<ApplyExpr>),
    Lambda(Box<LambdaExpr>),
    LetVar(Box<LetVarExpr>),
    IfThenElse(Box<IfThenElseExpr>),
    Unit,
    Tuple(Box<[Expr]>),
}

#[derive(Debug, Clone)]
pub struct ApplyExpr {
    pub fn_expr: Expr,
    pub arg_expr: Expr,
}

#[derive(Debug, Clone)]
pub struct LambdaExpr {
    pub param_name: LocalName,
    pub body_expr: Expr,
}

#[derive(Debug, Clone)]
pub struct LetVarExpr {
    pub var_name: LocalName,
    pub opt_type_decl: Option<TypeDecl>,
    pub def_expr: Expr,
    pub body_expr: Expr,
}

#[derive(Debug, Clone)]
pub struct IfThenElseExpr {
    pub cond_expr: Expr,
    pub consequent_expr: Expr,
    pub alternative_expr: Expr,
}

impl Expr {
    pub fn if_then_else(cond_expr: Expr, consequent_expr: Expr, alternative_expr: Expr) -> Self {
        Self::IfThenElse(
            IfThenElseExpr {
                cond_expr,
                consequent_expr,
                alternative_expr,
            }
            .into(),
        )
    }

    pub fn apply(fn_expr: Expr, arg_expr: Expr) -> Self {
        Self::Apply(ApplyExpr { fn_expr, arg_expr }.into())
    }

    pub fn let_var(
        var_name: LocalName,
        opt_type_decl: Option<TypeDecl>,
        def_expr: Expr,
        body_expr: Expr,
    ) -> Self {
        Self::LetVar(
            LetVarExpr {
                var_name,
                opt_type_decl,
                def_expr,
                body_expr,
            }
            .into(),
        )
    }

    pub fn lambda(param_name: LocalName, body_expr: Expr) -> Self {
        Self::Lambda(
            LambdaExpr {
                param_name,
                body_expr,
            }
            .into(),
        )
    }

    pub fn tuple(elements: &[Self]) -> Self {
        Self::Tuple(Box::from(elements))
    }

    pub fn const_expr(type_name: TypeName) -> Self {
        Self::Const(type_name)
    }
}

#[derive(Debug, Clone)]
pub struct TypeDecl {
    pub opt_free_type_vars: Option<Box<[TypeVarName]>>,
    pub type_decl_expr: TypeDeclExpr,
}

pub type TypeDeclExpr = TypeExpr<TVar>;

impl TypeDeclExpr {
    pub fn type_var(type_var_name: TypeVarName) -> TypeDeclExpr {
        TypeExpr::ext(TVar(type_var_name))
    }
}

#[derive(Clone, Debug)]
pub struct TVar(pub TypeVarName);

/* Patterns call out their variables so that we can check them once for duplicates and
use them without other concerns. */

#[derive(Debug, Clone)]
pub struct Pattern {
    pub vars: Box<[LocalName]>,
    pub root_element: PatternElement,
}

#[derive(Debug, Clone)]
pub enum PatternElement {
    Blank,
    Unit,
    Var(LocalName),
    Tuple(Box<[PatternElement]>),
}

impl PatternElement {
    pub fn blank() -> Self {
        Self::Blank
    }

    pub fn unit() -> Self {
        Self::Unit
    }

    pub fn var(var_name: LocalName) -> Self {
        Self::Var(var_name)
    }

    pub fn tuple(elements: &[PatternElement]) -> Self {
        Self::Tuple(Box::from(elements))
    }
}

impl Pattern {
    pub fn simple_var(var_name: LocalName) -> Self {
        Self {
            vars: Box::new([var_name.clone()]),
            root_element: PatternElement::var(var_name),
        }
    }

    pub fn to_simple_var(&self) -> Option<LocalName> {
        if self.vars.len() == 1 {
            if let PatternElement::Var(vname) = &self.root_element {
                Some(vname.clone())
            } else {
                None
            }
        } else {
            None
        }
    }
}
