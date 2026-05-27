/* Lambda calculus (curried) expressions. This also covers internalized type expressions. */

use crate::names::*;

#[derive(Debug, Clone)]
pub enum Expr {
    Var(VarName),
    Const(TypeName),
    Global(VarName),
    Apply(Box<ApplyExpr>),
    Lambda(Box<LambdaExpr>),
    Let(Box<LetExpr>),
    IfThenElse(Box<IfThenElseExpr>),
    Unit,
    Tuple(Box<[Expr]>),
}

#[derive(Debug, Clone)]
pub struct ApplyExpr {
    pub func_expr: Expr,
    pub arg_expr: Expr,
}

#[derive(Debug, Clone)]
pub struct LambdaExpr {
    pub var_name: VarName,
    pub body_expr: Expr,
}

#[derive(Debug, Clone)]
pub struct LetExpr {
    pub pattern: Pattern,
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

    pub fn apply(func_expr: Expr, arg_expr: Expr) -> Self {
        Self::Apply(
            ApplyExpr {
                func_expr,
                arg_expr,
            }
            .into(),
        )
    }

    pub fn let_expr(
        pattern: Pattern,
        opt_type_decl: Option<TypeDecl>,
        def_expr: Expr,
        body_expr: Expr,
    ) -> Self {
        Self::Let(
            LetExpr {
                pattern,
                opt_type_decl,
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

    pub fn tuple(elements: &[Self]) -> Self {
        Self::Tuple(Box::from(elements))
    }

    pub fn const_expr(type_name: TypeName) -> Self {
        Self::Const(type_name)
    }
}

#[derive(Debug, Clone)]
pub struct TypeDecl {
    pub opt_type_vars: Option<Box<[TypeVarName]>>,
    pub type_decl_expr: TypeDeclExpr,
}

#[derive(Debug, Clone)]
pub enum TypeDeclExpr {
    Unit,
    Named(TypeName),
    Var(TypeVarName),
    Func(Box<TypeDeclExprFunc>),
    Apply(Box<TypeDeclExprApply>),
    Tuple(Box<[TypeDeclExpr]>),
}

#[derive(Debug, Clone)]
pub struct TypeDeclExprFunc {
    pub param_type_decl_expr: TypeDeclExpr,
    pub result_type_decl_expr: TypeDeclExpr,
}

#[derive(Debug, Clone)]
pub struct TypeDeclExprApply {
    pub constructor_type_decl_expr: TypeDeclExpr,
    pub arg_type_decl_expr: TypeDeclExpr,
}

impl TypeDeclExpr {
    pub fn unit() -> Self {
        Self::Unit
    }

    pub fn named(type_name: TypeName) -> Self {
        Self::Named(type_name)
    }

    pub fn var(type_var_name: TypeVarName) -> Self {
        Self::Var(type_var_name)
    }

    pub fn func(param_type_decl_expr: Self, result_type_decl_expr: Self) -> Self {
        Self::Func(
            TypeDeclExprFunc {
                param_type_decl_expr,
                result_type_decl_expr,
            }
            .into(),
        )
    }

    pub fn apply(constructor_type_decl_expr: Self, arg_type_decl_expr: Self) -> Self {
        Self::Apply(
            TypeDeclExprApply {
                constructor_type_decl_expr,
                arg_type_decl_expr,
            }
            .into(),
        )
    }

    pub fn tuple(element_type_exprs: &[Self]) -> Self {
        Self::Tuple(element_type_exprs.into())
    }
}

/* Patterns call out their variables so that we can check them once for duplicates and
use them without other concerns. */

#[derive(Debug, Clone)]
pub struct Pattern {
    pub vars: Box<[VarName]>,
    pub root_element: PatternElement,
}

#[derive(Debug, Clone)]
pub enum PatternElement {
    Blank,
    Unit,
    Var(VarName),
    Tuple(Box<[PatternElement]>),
}

impl PatternElement {
    pub fn blank() -> Self {
        Self::Blank
    }

    pub fn unit() -> Self {
        Self::Unit
    }

    pub fn var(var_name: VarName) -> Self {
        Self::Var(var_name)
    }

    pub fn tuple(elements: &[PatternElement]) -> Self {
        Self::Tuple(Box::from(elements))
    }
}

impl Pattern {
    pub fn simple_var(var_name: VarName) -> Self {
        Self {
            vars: Box::new([var_name.clone()]),
            root_element: PatternElement::var(var_name),
        }
    }

    pub fn to_simple_var(&self) -> Option<VarName> {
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
