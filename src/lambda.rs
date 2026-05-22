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

#[derive(Debug)]
pub enum TypeExpr {
    Unit,
    Named(TypeName),
    Var(TypeVarName),
    Func(Box<TypeExprFunc>),
    Apply(Box<TypeExprApply>),
    Pair(Box<TypeExprPair>),
}

#[derive(Debug)]
struct TypeExprFunc {
    param_type_expr: TypeExpr,
    result_type_expr: TypeExpr,
}

#[derive(Debug)]
struct TypeExprApply {
    constructor_type_expr: TypeExpr,
    arg_type_expr: TypeExpr,
}

#[derive(Debug)]
struct TypeExprPair {
    first_type_expr: TypeExpr,
    second_type_expr: TypeExpr,
}

impl TypeExpr {
    pub fn unit() -> Self {
        Self::Unit
    }

    pub fn named(type_name: TypeName) -> Self {
        Self::Named(type_name)
    }

    pub fn var(type_var_name: TypeVarName) -> Self {
        Self::Var(type_var_name)
    }

    pub fn func(param_type_expr: Self, result_type_expr: Self) -> Self {
        Self::Func(
            TypeExprFunc {
                param_type_expr,
                result_type_expr,
            }
            .into(),
        )
    }

    pub fn apply(constructor_type_expr: Self, arg_type_expr: Self) -> Self {
        Self::Apply(
            TypeExprApply {
                constructor_type_expr,
                arg_type_expr,
            }
            .into(),
        )
    }

    pub fn pair(first_type_expr: Self, second_type_expr: Self) -> Self {
        Self::Pair(
            TypeExprPair {
                first_type_expr,
                second_type_expr,
            }
            .into(),
        )
    }
}
