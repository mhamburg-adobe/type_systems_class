/* Lambda calculus (curried) expressions. This also covers internalized type expressions. */

use crate::names::*;

#[derive(Debug)]
pub enum Expr {
    Var(VarName),
    Const(TypeName),
    Global(VarName),
    Apply(Box<ApplyExpr>),
    Lambda(Box<LambdaExpr>),
    Let(Box<LetExpr>),
    IfThenElse(Box<IfThenElseExpr>),
}

#[derive(Debug)]
pub struct ApplyExpr {
    pub func_expr: Expr,
    pub arg_expr: Expr,
}

#[derive(Debug)]
pub struct LambdaExpr {
    pub var_name: VarName,
    pub body_expr: Expr,
}

#[derive(Debug)]
pub struct LetExpr {
    pub var_name: VarName,
    pub def_expr: Expr,
    pub body_expr: Expr,
}

#[derive(Debug)]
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

    pub fn apply(func_expr: Expr, arg_expr: Expr) -> Self {
        Self::Apply(
            ApplyExpr {
                func_expr,
                arg_expr,
            }
            .into(),
        )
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

    pub fn lambda(var_name: VarName, body_expr: Expr) -> Self {
        Self::Lambda(
            LambdaExpr {
                var_name,
                body_expr,
            }
            .into(),
        )
    }

    pub fn const_expr(type_name: TypeName) -> Self {
        Self::Const(type_name)
    }
}
