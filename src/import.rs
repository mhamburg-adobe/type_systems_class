/* Convert external syntax to internal forms. */

use crate::expr::Expr;
use crate::global_type_decl::{GlobalTypeDecl, GlobalTypeDeclExpr};
use crate::names::{TypeName, ValueName};
use crate::pattern::{Pattern, PatternElement};
use crate::syntax as S;
use std::rc::Rc;

/* The primary function provided by this module converts "external" syntax
expressions to internal curried Lambda calculus form. */

pub fn import_global_expr<E: EnvLookup>(
    env: &E,
    value_name: &ValueName,
    expr: &S::Expr,
) -> Result<Expr, Error> {
    Context::new(env)
        .with_active_local_value_name(value_name, |inner_ctx| inner_ctx.import_expr(expr))
}

/* We can also import a type declaration expression. */

pub fn import_type_decl<E: EnvLookup>(
    env: &E,
    type_expr: &S::TypeExpr,
) -> Result<GlobalTypeDecl, Error> {
    Context::new(env).import_global_type_decl(type_expr)
}

/* Conversion checks that variables are defined at their point of use and that
such usage does not represent an illegal recursion.  */

pub enum Error {
    UndefinedVariable(ValueName),
    LambdasMustHaveParameters,
    UnitNotAllowedInLetTuple,
    NestedTuplesNotAllowedInLetTuple,
}

/* We need to look up values in the global environment containing previously defined
value names etc. */

pub trait EnvLookup {
    fn lookup_global_value(&self, value_name: &ValueName) -> Option<Rc<GlobalTypeDecl>>;
}

struct Context<'e, E: EnvLookup> {
    env: &'e E,
    active_local_value_names: Vec<ValueName>,
}

impl<'e, E: EnvLookup> Context<'e, E> {
    fn new(env: &'e E) -> Self {
        Self {
            env,
            active_local_value_names: Vec::new(),
        }
    }

    /* The core recursive loop for converting external expression syntax to curried
    Lambda calculus form.  */

    fn import_expr(&mut self, expr: &S::Expr) -> Result<Expr, Error> {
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
            SE::Lambda(lambda_expr) => {
                self.import_lambda(&lambda_expr.param_names, &lambda_expr.body_expr)
            }
            SE::IfThenElse(if_expr) => self.import_if(&if_expr.branches, &if_expr.else_expr),
            SE::Do(sub_expr) => self.import_expr(sub_expr),
            SE::Unit => Ok(Expr::Unit),
            SE::Tuple(elements) => self.import_tuple(elements),
        }
    }

    fn import_var(&mut self, value_name: &ValueName) -> Result<Expr, Error> {
        // When we import a value name, we check whether it is a local, global, or undefined.
        if self.active_local_value_names.contains(value_name) {
            Ok(Expr::Local(value_name.clone()))
        } else {
            match self.env.lookup_global_value(value_name) {
                Some(type_decl) => Ok(Expr::Global(value_name.clone(), type_decl)),
                None => Err(Error::UndefinedVariable(value_name.clone())),
            }
        }
    }

    fn import_const(&mut self, type_name: &TypeName) -> Result<Expr, Error> {
        Ok(Expr::const_expr(type_name.clone()))
    }

    fn import_apply(&mut self, func_expr: &S::Expr, arg_exprs: &[S::Expr]) -> Result<Expr, Error> {
        let mut final_expr = self.import_expr(func_expr)?;
        for arg_expr in arg_exprs.iter() {
            let imported_arg_expr = self.import_expr(arg_expr)?;
            final_expr = Expr::apply(final_expr, imported_arg_expr);
        }
        Ok(final_expr)
    }

    fn import_let(
        &mut self,
        s_pattern: &S::Pattern,
        opt_type_expr: &Option<S::TypeExpr>,
        s_def_expr: &S::Expr,
        s_body_expr: &S::Expr,
    ) -> Result<Expr, Error> {
        let pattern = self.import_pattern(s_pattern)?;
        let opt_global_type_decl = opt_type_expr
            .as_ref()
            .map(|td| self.import_global_type_decl(td))
            .transpose()?;
        let def_expr =
            self.with_pattern_vars(&pattern, |inner_ctx| inner_ctx.import_expr(s_def_expr))?;
        let body_expr =
            self.with_pattern_vars(&pattern, |inner_ctx| inner_ctx.import_expr(s_body_expr))?;
        Ok(Expr::let_pat(
            pattern,
            opt_global_type_decl,
            def_expr,
            body_expr,
        ))
    }

    fn import_pattern(&mut self, pattern: &S::Pattern) -> Result<Pattern, Error> {
        match pattern {
            S::Pattern::Blank(name) => Ok(Pattern::simple(PatternElement::blank(name.clone()))),
            S::Pattern::Unit => Ok(Pattern::unit()),
            S::Pattern::Parens(sub_pat) => self.import_pattern(sub_pat),
            S::Pattern::Tuple(elements) => {
                let pattern_elements: Vec<PatternElement> = elements
                    .iter()
                    .map(|element| self.import_pattern_element(element))
                    .collect::<Result<Vec<PatternElement>, Error>>()?;
                Ok(Pattern::tuple(pattern_elements))
            }
            S::Pattern::Var(var_name) => Ok(Pattern::simple(PatternElement::var(var_name.clone()))),
        }
    }

    fn import_pattern_element(
        &mut self,
        pattern_element: &S::Pattern,
    ) -> Result<PatternElement, Error> {
        match pattern_element {
            S::Pattern::Blank(name) => Ok(PatternElement::blank(name.clone())),
            S::Pattern::Var(var_name) => Ok(PatternElement::var(var_name.clone())),
            S::Pattern::Parens(_) => Err(Error::NestedTuplesNotAllowedInLetTuple),
            S::Pattern::Tuple(_) => Err(Error::NestedTuplesNotAllowedInLetTuple),
            S::Pattern::Unit => Err(Error::UnitNotAllowedInLetTuple),
        }
    }

    fn with_pattern_vars<X, F>(&mut self, pattern: &Pattern, inner: F) -> X
    where
        F: FnOnce(&mut Self) -> X,
    {
        let old_height = self.active_local_value_names.len();
        self.push_pattern_vars(pattern);
        let rx = inner(self);
        self.active_local_value_names.truncate(old_height);
        rx
    }

    fn push_pattern_vars(&mut self, pattern: &Pattern) {
        match pattern {
            Pattern::Simple(element) => self.push_pattern_element_var(element),
            Pattern::Unit => (),
            Pattern::Tuple(elements) => {
                for element in elements.iter() {
                    self.push_pattern_element_var(element)
                }
            }
        }
    }

    fn push_pattern_element_var(&mut self, pattern_element: &PatternElement) {
        match pattern_element {
            PatternElement::Var(value_name) => {
                self.active_local_value_names.push(value_name.clone())
            }
            PatternElement::Blank(_) => (),
        }
    }

    fn import_tuple(&mut self, elements: &[S::Expr]) -> Result<Expr, Error> {
        let imported_elements = elements
            .iter()
            .map(|e| self.import_expr(e))
            .collect::<Result<Vec<Expr>, Error>>()?;
        Ok(Expr::tuple(&imported_elements))
    }

    fn import_lambda(
        &mut self,
        param_names: &[ValueName],
        body_expr: &S::Expr,
    ) -> Result<Expr, Error> {
        if param_names.is_empty() {
            Err(Error::LambdasMustHaveParameters)
        } else {
            let var_name = &param_names[0];
            let inner_expr = self.with_active_local_value_name(var_name, |ctx| {
                let remaining_params = &param_names[1..];
                if remaining_params.is_empty() {
                    ctx.import_expr(body_expr)
                } else {
                    ctx.import_lambda(remaining_params, body_expr)
                }
            })?;
            Ok(Expr::lambda(Pattern::Simple(PatternElement::Var(var_name.clone())), inner_expr))
        }
    }

    fn import_if(&mut self, branches: &[S::IfBranch], else_expr: &S::Expr) -> Result<Expr, Error> {
        let mut final_expr = self.import_expr(else_expr)?;
        for branch in branches.iter().rev() {
            let cond_expr = self.import_expr(&branch.cond_expr)?;
            let consequent_expr = self.import_expr(&branch.consequent_expr)?;
            final_expr = Expr::if_then_else(cond_expr, consequent_expr, final_expr)
        }
        Ok(final_expr)
    }

    fn with_active_local_value_name<X, F>(
        &mut self,
        var_name: &ValueName,
        inner: F,
    ) -> Result<X, Error>
    where
        F: Fn(&mut Self) -> Result<X, Error>,
    {
        self.with_active_local_value_names(std::slice::from_ref(var_name), inner)
    }

    fn with_active_local_value_names<X, F>(
        &mut self,
        var_names: &[ValueName],
        inner: F,
    ) -> Result<X, Error>
    where
        F: Fn(&mut Self) -> Result<X, Error>,
    {
        // FIXME: If we wanted to do checking for shadowing, this is where it
        // should go. We might also want to distinguish between shadowing within
        // the slice and shadowing existing variables.
        let old_height = self.active_local_value_names.len();
        for var_name in var_names.iter() {
            self.active_local_value_names.push(var_name.clone())
        }
        let rx = inner(self);
        self.active_local_value_names.truncate(old_height);
        rx
    }
}

impl<'e, E: EnvLookup> Context<'e, E> {
    fn import_global_type_decl(&self, type_expr: &S::TypeExpr) -> Result<GlobalTypeDecl, Error> {
        let global_type_decl_expr = self.import_global_type_decl_expr(type_expr)?;
        Ok(GlobalTypeDecl::new(global_type_decl_expr))
    }

    fn import_global_type_decl_expr(
        &self,
        type_expr: &S::TypeExpr,
    ) -> Result<GlobalTypeDeclExpr, Error> {
        use S::TypeExpr as STE;
        match type_expr {
            STE::Unit => Ok(GlobalTypeDeclExpr::unit()),
            STE::Parens(sub_type_expr) => self.import_global_type_decl_expr(sub_type_expr),
            STE::Named(type_name) => Ok(GlobalTypeDeclExpr::named(type_name)),
            STE::Var(type_var_name) => Ok(GlobalTypeDeclExpr::type_var(type_var_name.clone())),
            STE::Func(type_expr_func) => {
                let param_type_decl_expr =
                    self.import_global_type_decl_expr(&type_expr_func.param_type_expr)?;
                let result_type_decl_expr =
                    self.import_global_type_decl_expr(&type_expr_func.result_type_expr)?;
                Ok(GlobalTypeDeclExpr::func(
                    param_type_decl_expr,
                    result_type_decl_expr,
                ))
            }
            STE::Tuple(element_type_exprs) => {
                let imported_type_decl_exprs = element_type_exprs
                    .iter()
                    .map(|te| self.import_global_type_decl_expr(te))
                    .collect::<Result<Vec<GlobalTypeDeclExpr>, Error>>()?;
                Ok(GlobalTypeDeclExpr::tuple(imported_type_decl_exprs))
            }
            STE::Apply(type_expr_apply) => {
                let mut result_type_decl_expr =
                    self.import_global_type_decl_expr(&type_expr_apply.constructor_type_expr)?;
                for arg_type_expr in &type_expr_apply.arg_type_exprs {
                    let arg_type_decl_expr = self.import_global_type_decl_expr(arg_type_expr)?;
                    result_type_decl_expr =
                        GlobalTypeDeclExpr::apply(result_type_decl_expr, arg_type_decl_expr);
                }
                Ok(result_type_decl_expr)
            }
        }
    }
}
