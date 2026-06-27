/* Convert external syntax to internal forms. */

use crate::expr::Expr;
use crate::global_type_decl::{GlobalTypeDecl, GlobalTypeDeclExpr};
use crate::names::{TypeName, ValueName};
use crate::pattern::Pattern;
use crate::syntax as S;

/* The primary function provided by this module converts "external" syntax
expressions to internal curried Lambda calculus form. */

pub fn import_global_expr(expr: &S::Expr) -> Expr {
    Context::new().import_expr(expr)
}

/* We can also import a type declaration expression. */

pub fn import_type_decl(type_expr: &S::TypeExpr) -> GlobalTypeDecl {
    Context::new().import_global_type_decl(type_expr)
}

/* We need to look up values in the global environment containing previously defined
value names etc. */

struct Context {}

impl Context {
    fn new() -> Self {
        Self {}
    }

    /* The core recursive loop for converting external expression syntax to curried
    Lambda calculus form.  */

    fn import_expr(&mut self, expr: &S::Expr) -> Expr {
        use S::Expr as SE;
        match expr {
            SE::Parens(sub_expr) => self.import_expr(sub_expr),
            SE::Var(var_name) => self.import_var(var_name),
            SE::Const(type_name) => self.import_const(type_name),
            SE::Apply(apply_expr) => {
                self.import_apply(&apply_expr.func_expr, &apply_expr.arg_exprs)
            }
            SE::Let(let_expr) => self.import_let(
                &let_expr.pattern,
                &let_expr.opt_type_expr,
                &let_expr.def_expr,
                &let_expr.body_expr,
            ),
            SE::Lambda(lambda_expr) => self.import_lambda(
                &lambda_expr.first_param_pat,
                &lambda_expr.extra_param_pats,
                &lambda_expr.body_expr,
            ),
            SE::IfThenElse(if_expr) => self.import_if(&if_expr.branches, &if_expr.else_expr),
            SE::Do(sub_expr) => self.import_expr(sub_expr),
            SE::Unit => Expr::Unit,
            SE::Tuple(elements) => self.import_tuple(elements),
        }
    }

    fn import_var(&mut self, value_name: &ValueName) -> Expr {
        Expr::Var(value_name.clone())
    }

    fn import_const(&mut self, type_name: &TypeName) -> Expr {
        Expr::const_expr(type_name.clone())
    }

    fn import_apply(&mut self, func_expr: &S::Expr, arg_exprs: &[S::Expr]) -> Expr {
        let mut final_expr = self.import_expr(func_expr);
        for arg_expr in arg_exprs.iter() {
            let imported_arg_expr = self.import_expr(arg_expr);
            final_expr = Expr::apply(final_expr, imported_arg_expr);
        }
        final_expr
    }

    fn import_let(
        &mut self,
        s_pattern: &S::Pattern,
        opt_type_expr: &Option<S::TypeExpr>,
        s_def_expr: &S::Expr,
        s_body_expr: &S::Expr,
    ) -> Expr {
        let pattern = self.import_pattern(s_pattern);
        let opt_global_type_decl = opt_type_expr
            .as_ref()
            .map(|td| self.import_global_type_decl(td));
        let def_expr = self.import_expr(s_def_expr);
        let body_expr = self.import_expr(s_body_expr);
        Expr::let_pat(pattern, opt_global_type_decl, def_expr, body_expr)
    }

    fn import_pattern(&mut self, pattern: &S::Pattern) -> Pattern {
        match pattern {
            S::Pattern::Blank(name) => Pattern::blank(name.clone()),
            S::Pattern::Unit => Pattern::unit(),
            S::Pattern::Parens(sub_pat) => self.import_pattern(sub_pat),
            S::Pattern::Tuple(elements) => {
                let pattern_elements: Vec<Pattern> = elements
                    .iter()
                    .map(|element| self.import_pattern(element))
                    .collect::<Vec<Pattern>>();
                Pattern::tuple(pattern_elements)
            }
            S::Pattern::Var(var_name) => Pattern::var(var_name.clone()),
        }
    }

    fn import_tuple(&mut self, elements: &[S::Expr]) -> Expr {
        let imported_elements = elements
            .iter()
            .map(|e| self.import_expr(e))
            .collect::<Vec<Expr>>();
        Expr::tuple(&imported_elements)
    }

    fn import_lambda(
        &mut self,
        first_param_pat: &S::Pattern,
        extra_param_pats: &[S::Pattern],
        body_expr: &S::Expr,
    ) -> Expr {
        let param_pat = self.import_pattern(first_param_pat);
        let inner_expr = if extra_param_pats.is_empty() {
            self.import_expr(body_expr)
        } else {
            self.import_lambda(&extra_param_pats[0], &extra_param_pats[1..], body_expr)
        };
        Expr::lambda(param_pat, inner_expr)
    }

    fn import_if(&mut self, branches: &[S::IfBranch], else_expr: &S::Expr) -> Expr {
        let mut final_expr = self.import_expr(else_expr);
        for branch in branches.iter().rev() {
            let cond_expr = self.import_expr(&branch.cond_expr);
            let consequent_expr = self.import_expr(&branch.consequent_expr);
            final_expr = Expr::if_then_else(cond_expr, consequent_expr, final_expr)
        }
        final_expr
    }
}

impl Context {
    fn import_global_type_decl(&self, type_expr: &S::TypeExpr) -> GlobalTypeDecl {
        let global_type_decl_expr = self.import_global_type_decl_expr(type_expr);
        GlobalTypeDecl::new(global_type_decl_expr)
    }

    fn import_global_type_decl_expr(&self, type_expr: &S::TypeExpr) -> GlobalTypeDeclExpr {
        use S::TypeExpr as STE;
        match type_expr {
            STE::Unit => GlobalTypeDeclExpr::unit(),
            STE::Parens(sub_type_expr) => self.import_global_type_decl_expr(sub_type_expr),
            STE::Named(type_name) => GlobalTypeDeclExpr::named(type_name.clone()),
            STE::Var(type_var_name) => GlobalTypeDeclExpr::type_var(type_var_name.clone()),
            STE::Func(type_expr_func) => {
                let param_type_decl_expr =
                    self.import_global_type_decl_expr(&type_expr_func.param_type_expr);
                let result_type_decl_expr =
                    self.import_global_type_decl_expr(&type_expr_func.result_type_expr);
                GlobalTypeDeclExpr::func(param_type_decl_expr, result_type_decl_expr)
            }
            STE::Tuple(element_type_exprs) => {
                let imported_type_decl_exprs = element_type_exprs
                    .iter()
                    .map(|te| self.import_global_type_decl_expr(te))
                    .collect::<Vec<GlobalTypeDeclExpr>>();
                GlobalTypeDeclExpr::tuple(imported_type_decl_exprs)
            }
            STE::Apply(type_expr_apply) => {
                let mut result_type_decl_expr =
                    self.import_global_type_decl_expr(&type_expr_apply.constructor_type_expr);
                for arg_type_expr in &type_expr_apply.arg_type_exprs {
                    let arg_type_decl_expr = self.import_global_type_decl_expr(arg_type_expr);
                    result_type_decl_expr =
                        GlobalTypeDeclExpr::apply(result_type_decl_expr, arg_type_decl_expr);
                }
                result_type_decl_expr
            }
            STE::ForAll(type_expr_for_all) => {
                let sub_expr = self.import_global_type_decl_expr(&type_expr_for_all.sub_expr);
                GlobalTypeDeclExpr::for_all(&type_expr_for_all.type_vars, sub_expr)
            }
        }
    }
}
