/* Lambda calculus (curried) expressions. This also covers internalized type expressions. */

use crate::global_type_decl::GlobalTypeDecl;
use crate::names::{ TypeName, ValueName };
use std::rc::Rc;

/* For types and type variables, we just use the types defined in syntax. */


#[derive(Debug, Clone)]
pub enum Expr {
    Local(ValueName),
    Const(TypeName),
    Global(ValueName, Rc<GlobalTypeDecl>),
    Apply(Box<ApplyExpr>),
    Lambda(Box<LambdaExpr>),
    LetVar(Box<LetVarExpr>),
    LetTuple(Box<LetTupleExpr>),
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
pub struct LetVarExpr {
    pub var_name: ValueName,
    pub opt_type_decl: Option<GlobalTypeDecl>,
    pub def_expr: Expr,
    pub body_expr: Expr,
}

#[derive(Debug, Clone)]
pub struct LetTupleExpr {
    pub element_names: Box<[Option<ValueName>]>,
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

    pub fn let_var(
        var_name: ValueName,
        opt_type_decl: Option<GlobalTypeDecl>,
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

    pub fn let_tuple(
        element_names: &[Option<ValueName>],
        opt_type_decl: Option<GlobalTypeDecl>,
        def_expr: Expr,
        body_expr: Expr,
    ) -> Self {
        Self::LetTuple(
            LetTupleExpr {
                element_names: element_names.into(),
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
