/* We have support for global type declarations. */

use crate::type_expr::TypeExpr;

pub type GlobalTypeDeclExpr = TypeExpr<crate::never::Never>;

#[derive(Clone, Debug)]
pub struct GlobalTypeDecl {
    type_expr: GlobalTypeDeclExpr,
}

impl GlobalTypeDecl {
    pub fn new(type_expr: GlobalTypeDeclExpr) -> Self {
        Self { type_expr }
    }

    pub fn type_expr(&self) -> &GlobalTypeDeclExpr {
        &self.type_expr
    }

    pub fn to_type_expr<A: Clone>(&self) -> TypeExpr<A> {
        self.type_expr.map(&mut |x| x.from_never() )
    }
}

/*
use std::collections::HashSet;

let free_type_vars: Vec<TypeVarName> = type_expr
            .iter()
            .map(TypeVarName::clone)
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
*/
