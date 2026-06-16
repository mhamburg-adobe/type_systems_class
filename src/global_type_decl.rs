/* We have support for global type declarations. */

use crate::syntax::TypeVarName;
use crate::type_expr::TypeExpr;
use std::collections::HashSet;

pub type GlobalTypeDeclExpr = TypeExpr<TypeVarName>;

impl GlobalTypeDeclExpr {
    pub fn type_var(type_var_name: TypeVarName) -> Self {
        GlobalTypeDeclExpr::ext(type_var_name)
    }
}

#[derive(Clone, Debug)]
pub struct GlobalTypeDecl {
    free_type_vars: Vec<TypeVarName>,
    type_expr: GlobalTypeDeclExpr,
}

impl GlobalTypeDecl {
    pub fn new(type_expr: GlobalTypeDeclExpr) -> Self {
        let free_type_vars: Vec<TypeVarName> = type_expr
            .iter()
            .map(TypeVarName::clone)
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        Self {
            free_type_vars,
            type_expr,
        }
    }

    pub fn type_expr(&self) -> &GlobalTypeDeclExpr {
        &self.type_expr
    }

    pub fn free_type_vars(&self) -> &Vec<TypeVarName> {
        &self.free_type_vars
    }
}
