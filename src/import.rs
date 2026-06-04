/* Convert external syntax to internal forms. */

use crate::lambda as L;
use crate::syntax as S;
use std::rc::Rc;

/* The primary function provided by this module converts "external" syntax
expressions to internal curried Lambda calculus form. */

pub fn import_expr<E: EnvLookup>(env: &E, expr: &S::Expr) -> Result<L::Expr, Error> {
    Context::new(env).import_expr(expr)
}

/* We can also import a type declaration expression. */

pub fn import_type_decl<E: EnvLookup>(
    env: &E,
    type_expr: &S::TypeExpr,
) -> Result<L::TypeDecl, Error> {
    Context::new(env).import_type_decl(type_expr)
}

/* Conversion checks that variables are defined at their point of use and that
such usage does not represent an illegal recursion.  */

pub enum Error {
    RecursiveVariableUsage(S::ValueName),
    UndefinedVariable(S::ValueName),
    RepeatedVariableInPattern(S::ValueName),
    LambdasMustHaveParameters,
    PatternsAreNotSupportedInLet(S::Pattern),
}

impl std::fmt::Debug for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> Result<(), std::fmt::Error> {
        match self {
            Error::RecursiveVariableUsage(var_name) => {
                write!(f, "Illegal recursive variable usage: {:#?}", var_name)
            }
            Error::UndefinedVariable(var_name) => {
                write!(f, "Illegal undefined variable: {:#?}", var_name)
            }
            Error::RepeatedVariableInPattern(var_name) => {
                write!(f, "Illegal repeated variable in pattern: {:#?}", var_name)
            }
            Error::LambdasMustHaveParameters => write!(f, "Lambda must have parameters"),
            Error::PatternsAreNotSupportedInLet(pattern) => {
                write!(f, "Patterns are not yet supported in let: {:#?}", pattern)
            }
        }
    }
}

/* We need to look up values in the global environment containing previously defined
value names etc. */

pub trait EnvLookup {
    fn lookup_global_value(&self, value_name: &S::ValueName) -> Option<Rc<L::TypeDecl>>;
}

struct Context<'e, E: EnvLookup> {
    env: &'e E,
    active_local_value_names: Vec<S::ValueName>,
    active_type_vars: Vec<S::TypeVarName>,
}

impl<'e, E: EnvLookup> Context<'e, E> {
    fn new(env: &'e E) -> Self {
        Self {
            env,
            active_local_value_names: Vec::new(),
            active_type_vars: Vec::new(),
        }
    }

    /* The core recursive loop for converting external expression syntax to curried
    Lambda calculus form.  */

    fn import_expr(&mut self, expr: &S::Expr) -> Result<L::Expr, Error> {
        use S::Expr as E;
        match expr {
            E::Parens(sub_expr) => self.import_expr(sub_expr),
            E::Var(var_name) => self.import_var(var_name),
            E::Const(type_name) => self.import_const(type_name),
            E::Apply(apply_expr) => self.import_apply(&apply_expr.func_expr, &apply_expr.arg_exprs),
            E::Let(let_expr) => self.import_let(
                &let_expr.pattern,
                &let_expr.opt_type_expr,
                &let_expr.def_expr,
                &let_expr.body_expr,
            ),
            E::Lambda(lambda_expr) => {
                self.import_lambda(&lambda_expr.param_names, &lambda_expr.body_expr)
            }
            E::IfThenElse(if_expr) => self.import_if(&if_expr.branches, &if_expr.else_expr),
            E::Do(sub_expr) => self.import_expr(sub_expr),
            E::Unit => Ok(L::Expr::Unit),
            E::Tuple(elements) => self.import_tuple(elements),
        }
    }

    fn import_var(&mut self, value_name: &S::ValueName) -> Result<L::Expr, Error> {
        // When we import a value name, we check whether it is a local, global, or undefined.
        if self.active_local_value_names.contains(value_name) {
            Ok(L::Expr::Local(L::LocalName::from_value_name(value_name)))
        } else {
            match self.env.lookup_global_value(value_name) {
                Some(type_decl) => Ok(L::Expr::Global(
                    L::GlobalName::from_value_name(value_name),
                    type_decl,
                )),
                None => Err(Error::UndefinedVariable(value_name.clone())),
            }
        }
    }

    fn import_const(&mut self, type_name: &S::TypeName) -> Result<L::Expr, Error> {
        Ok(L::Expr::const_expr(type_name.clone()))
    }

    fn import_apply(
        &mut self,
        func_expr: &S::Expr,
        arg_exprs: &[S::Expr],
    ) -> Result<L::Expr, Error> {
        let mut final_expr = self.import_expr(func_expr)?;
        for arg_expr in arg_exprs.iter() {
            let imported_arg_expr = self.import_expr(arg_expr)?;
            final_expr = L::Expr::apply(final_expr, imported_arg_expr);
        }
        Ok(final_expr)
    }

    fn import_let(
        &mut self,
        pattern: &S::Pattern,
        opt_type_expr: &Option<S::TypeExpr>,
        def_expr: &S::Expr,
        body_expr: &S::Expr,
    ) -> Result<L::Expr, Error> {
        let def_pattern = self.import_pattern(pattern)?;
        let opt_type_decl = opt_type_expr
            .as_ref()
            .map(|td| self.import_type_decl(td))
            .transpose()?;
        let type_decl_type_vars = opt_type_decl
            .as_ref()
            .map(|type_decl| unwrap_opt_boxed_slice(&type_decl.opt_type_vars))
            .unwrap_or_default();
        let def_expr = self.with_active_type_vars(type_decl_type_vars, |inner_ctx| {
            inner_ctx.with_pattern_vars(&def_pattern, |inner_ctx2| inner_ctx2.import_expr(def_expr))
        })?;
        let body_expr = self.with_pattern_vars(&def_pattern, |ctx| ctx.import_expr(body_expr))?;
        if let Some(var_name) = def_pattern.to_simple_var() {
            Ok(L::Expr::let_var(
                var_name,
                opt_type_decl,
                def_expr,
                body_expr,
            ))
        } else {
            Err(Error::PatternsAreNotSupportedInLet(pattern.clone()))
        }
    }

    fn import_tuple(&mut self, elements: &[S::Expr]) -> Result<L::Expr, Error> {
        let imported_elements = elements
            .iter()
            .map(|e| self.import_expr(e))
            .collect::<Result<Vec<L::Expr>, Error>>()?;
        Ok(L::Expr::tuple(&imported_elements))
    }

    fn import_lambda(
        &mut self,
        param_names: &[S::ValueName],
        body_expr: &S::Expr,
    ) -> Result<L::Expr, Error> {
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
            Ok(L::Expr::lambda(
                L::LocalName::from_value_name(var_name),
                inner_expr,
            ))
        }
    }

    fn import_if(
        &mut self,
        branches: &[S::IfBranch],
        else_expr: &S::Expr,
    ) -> Result<L::Expr, Error> {
        let mut final_expr = self.import_expr(else_expr)?;
        for branch in branches.iter().rev() {
            let cond_expr = self.import_expr(&branch.cond_expr)?;
            let consequent_expr = self.import_expr(&branch.consequent_expr)?;
            final_expr = L::Expr::if_then_else(cond_expr, consequent_expr, final_expr)
        }
        Ok(final_expr)
    }

    fn with_active_local_value_name<X, F>(
        &mut self,
        var_name: &S::ValueName,
        inner: F,
    ) -> Result<X, Error>
    where
        F: Fn(&mut Self) -> Result<X, Error>,
    {
        self.with_active_local_value_names(std::slice::from_ref(var_name), inner)
    }

    fn with_pattern_vars<X, F>(&mut self, pattern: &L::Pattern, inner: F) -> Result<X, Error>
    where
        F: Fn(&mut Self) -> Result<X, Error>,
    {
        self.with_active_local_value_names(
            &pattern
                .vars
                .iter()
                .map(L::LocalName::as_value_name)
                .collect::<Vec<S::ValueName>>(),
            inner,
        )
    }

    fn with_active_local_value_names<X, F>(
        &mut self,
        var_names: &[S::ValueName],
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

    fn with_active_type_vars<X, F>(
        &mut self,
        type_vars: &[S::TypeVarName],
        inner: F,
    ) -> Result<X, Error>
    where
        F: Fn(&mut Self) -> Result<X, Error>,
    {
        let old_height = self.active_type_vars.len();
        for type_var_name in type_vars.iter() {
            self.active_type_vars.push(type_var_name.clone());
        }
        let rx = inner(self);
        self.active_type_vars.truncate(old_height);
        rx
    }

    fn import_pattern(&mut self, pattern: &S::Pattern) -> Result<L::Pattern, Error> {
        let mut pat_vars = Vec::new();
        let root_element = self.import_pattern_element(&mut pat_vars, pattern)?;
        Ok(L::Pattern {
            vars: Box::from(pat_vars),
            root_element,
        })
    }

    fn import_pattern_element(
        &mut self,
        pat_vars: &mut Vec<L::LocalName>,
        pattern: &S::Pattern,
    ) -> Result<L::PatternElement, Error> {
        match pattern {
            S::Pattern::Blank(_) => Ok(L::PatternElement::blank()),
            S::Pattern::Unit => Ok(L::PatternElement::unit()),
            S::Pattern::Parens(sub_pat) => self.import_pattern_element(pat_vars, sub_pat),
            S::Pattern::Tuple(elements) => {
                let imported_elements = elements
                    .iter()
                    .map(|element| self.import_pattern_element(pat_vars, element))
                    .collect::<Result<Vec<L::PatternElement>, Error>>()?;
                Ok(L::PatternElement::tuple(&imported_elements))
            }
            S::Pattern::Var(var_name) => {
                let local_var_name = L::LocalName::from_value_name(var_name);
                if pat_vars.contains(&local_var_name) {
                    Err(Error::RepeatedVariableInPattern(var_name.clone()))
                } else {
                    pat_vars.push(local_var_name.clone());
                    Ok(L::PatternElement::var(local_var_name))
                }
            }
        }
    }
}

impl<'e, E: EnvLookup> Context<'e, E> {
    fn import_type_decl(&self, type_expr: &S::TypeExpr) -> Result<L::TypeDecl, Error> {
        let mut free_type_vars = Vec::new();
        let type_decl_expr = self.import_type_decl_expr(&mut free_type_vars, type_expr)?;
        Ok(L::TypeDecl {
            opt_type_vars: if free_type_vars.is_empty() {
                None
            } else {
                Some(free_type_vars.into_boxed_slice())
            },
            type_decl_expr,
        })
    }

    fn import_type_decl_expr(
        &self,
        free_type_vars: &mut Vec<S::TypeVarName>,
        type_expr: &S::TypeExpr,
    ) -> Result<L::TypeDeclExpr, Error> {
        use S::TypeExpr as STE;
        match type_expr {
            STE::Unit => Ok(L::TypeDeclExpr::unit()),
            STE::Parens(sub_type_expr) => self.import_type_decl_expr(free_type_vars, sub_type_expr),
            STE::Named(type_name) => Ok(L::TypeDeclExpr::named(type_name)),
            STE::Var(type_var_name) => {
                // Check for existing type variable in context
                if free_type_vars.contains(type_var_name) {
                    /* Already defined */
                } else if self.active_type_vars.contains(type_var_name) {
                    /* Already defined */
                } else {
                    free_type_vars.push(type_var_name.clone());
                }
                Ok(L::TypeDeclExpr::type_var(type_var_name.clone()))
            }
            STE::Func(type_expr_func) => {
                let param_type_decl_expr =
                    self.import_type_decl_expr(free_type_vars, &type_expr_func.param_type_expr)?;
                let result_type_decl_expr =
                    self.import_type_decl_expr(free_type_vars, &type_expr_func.result_type_expr)?;
                Ok(L::TypeDeclExpr::func(
                    param_type_decl_expr,
                    result_type_decl_expr,
                ))
            }
            STE::Tuple(element_type_exprs) => {
                let imported_type_decl_exprs = element_type_exprs
                    .iter()
                    .map(|te| self.import_type_decl_expr(free_type_vars, te))
                    .collect::<Result<Vec<L::TypeDeclExpr>, Error>>()?;
                Ok(L::TypeDeclExpr::tuple(imported_type_decl_exprs))
            }
            STE::Apply(type_expr_apply) => {
                let mut result_type_decl_expr = self.import_type_decl_expr(
                    free_type_vars,
                    &type_expr_apply.constructor_type_expr,
                )?;
                for arg_type_expr in &type_expr_apply.arg_type_exprs {
                    let arg_type_decl_expr =
                        self.import_type_decl_expr(free_type_vars, arg_type_expr)?;
                    result_type_decl_expr =
                        L::TypeDeclExpr::apply(result_type_decl_expr, arg_type_decl_expr);
                }
                Ok(result_type_decl_expr)
            }
        }
    }
}

fn unwrap_opt_boxed_slice<T>(opt_boxed: &Option<Box<[T]>>) -> &[T] {
    opt_boxed.as_ref().map(|boxed| &**boxed).unwrap_or_default()
}
