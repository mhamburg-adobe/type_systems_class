/* Lambda calculus (curried) expressions. This also covers internalized type expressions. */

use crate::global_type_decl::GlobalTypeDecl;
use crate::names::{TypeName, ValueName};
use std::rc::Rc;

/* For types and type variables, we just use the types defined in syntax. */

#[derive(Debug, Clone)]
pub enum Expr {
    Local(ValueName),
    Const(TypeName),
    Global(ValueName, Rc<GlobalTypeDecl>),
    Apply(Box<ApplyExpr>),
    Lambda(Box<LambdaExpr>),
    LetPat(Box<LetPatExpr>),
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
    pub param_name: ValueName,
    pub body_expr: Expr,
}

#[derive(Debug, Clone)]
pub struct LetPatExpr {
    pub pattern: Pattern,
    pub opt_type_decl: Option<GlobalTypeDecl>,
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

    pub fn let_pat(
        pattern: Pattern,
        opt_type_decl: Option<GlobalTypeDecl>,
        def_expr: Expr,
        body_expr: Expr,
    ) -> Self {
        Self::LetPat(
            LetPatExpr {
                pattern,
                opt_type_decl,
                def_expr,
                body_expr,
            }
            .into(),
        )
    }

    pub fn lambda(param_name: ValueName, body_expr: Expr) -> Self {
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

/* Patterns are very simple minded right now. We have leaf elements naming values (or choosing not to name them)
and we have unit, single elements, or tuples. In particular, they do not support nesting. A fuller version
would support such nesting and also things like constructor names, but for pedagogical purposes this is enough
to work through the logic. */

#[derive(Debug, Clone)]
pub enum PatternElement {
    Blank(ValueName),
    Var(ValueName)
}

impl PatternElement {
    pub fn blank( value_name: ValueName ) -> Self {
        Self::Blank( value_name )
    }

    pub fn var( value_name: ValueName ) -> Self {
        Self::Var( value_name )
    }
}

#[derive(Debug, Clone)]
pub enum Pattern{
    Unit,
    Simple(PatternElement),
    Tuple(Box<[PatternElement]>)
}

impl Pattern {
    pub fn unit() -> Self {
        Self::Unit
    }

    pub fn simple(element: PatternElement) -> Self {
        Self::Simple(element)
    }

    pub fn tuple(elements: Vec<PatternElement>) -> Self {
        Self::Tuple(elements.into())
    }
}