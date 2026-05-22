/* Convert external syntax to internal forms. */

use crate::lambda;
use crate::names::*;
use crate::syntax;

/* The primary function provided by this module converts "external" syntax
expressions to internal curried Lambda calculus form. */

pub fn import_expr<E: EnvLookup>(env: &E, expr: &syntax::Expr) -> Result<lambda::Expr, Error> {
    Context::new(env).import_expr(expr)
}

/* Conversion checks that variables are defined at their point of use and that
such usage does not represent an illegal recursion.  */

#[derive(Debug)]
pub enum Error {
    RecursiveVariableUsage(VarName),
    UndefinedVariable(VarName),
}

/* We need to look up values in the global environment containing previously defined
value names etc. */

pub trait EnvLookup {
    fn lookup_global_value(&self, value_name: &VarName) -> Option<()>;
}

struct Context<'e, E: EnvLookup> {
    env: &'e E,
    locals: Vec<VarEntry>,
}

struct VarEntry {
    var_name: VarName,
    block_recursion: bool,
}

impl<'e, E: EnvLookup> Context<'e, E> {
    fn new(env: &'e E) -> Self {
        Self {
            env,
            locals: Vec::new(),
        }
    }

    /* The core recursive loop for converting external expression syntax to curried
    Lambda calculus form.  */

    fn import_expr(&mut self, expr: &syntax::Expr) -> Result<lambda::Expr, Error> {
        use syntax::Expr;
        match expr {
            Expr::Parens(sub_expr) => self.import_expr(sub_expr),
            Expr::Var(var_name) => self.import_var(var_name),
            Expr::Const(type_name) => self.import_const(type_name),
            Expr::Apply(apply_expr) => {
                self.import_apply(&apply_expr.func_expr, &apply_expr.arg_exprs)
            }
            Expr::Let(let_expr) => {
                self.import_let(&let_expr.var_name, &let_expr.def_expr, &let_expr.body_expr)
            }
            Expr::Lambda(lambda_expr) => {
                self.import_lambda(&lambda_expr.param_names, &lambda_expr.body_expr)
            }
            Expr::IfThenElse(if_expr) => self.import_if(&if_expr.branches, &if_expr.else_expr),
            Expr::Do(sub_expr) => self.import_expr(sub_expr),
            Expr::Unit => Ok(lambda::Expr::Unit),
            Expr::Tuple(elements) => self.import_tuple(&elements),
        }
    }

    fn import_var(&mut self, var_name: &VarName) -> Result<lambda::Expr, Error> {
        // When we import a variable we check that is defined and allows recursion.
        match self
            .locals
            .iter()
            .find(|&entry| entry.var_name == *var_name)
        {
            Some(entry) => {
                if entry.block_recursion {
                    Err(Error::RecursiveVariableUsage(var_name.clone()))
                } else {
                    Ok(lambda::Expr::Var(var_name.clone()))
                }
            }
            None => match self.env.lookup_global_value(var_name) {
                Some(()) => Ok(lambda::Expr::Global(var_name.clone())),
                None => Err(Error::UndefinedVariable(var_name.clone())),
            },
        }
    }

    fn import_const(&mut self, type_name: &TypeName) -> Result<lambda::Expr, Error> {
        Ok(lambda::Expr::const_expr(type_name.clone()))
    }

    fn import_apply(
        &mut self,
        func_expr: &syntax::Expr,
        arg_exprs: &[syntax::Expr],
    ) -> Result<lambda::Expr, Error> {
        let mut final_expr = self.import_expr(func_expr)?;
        for arg_expr in arg_exprs.iter() {
            let imported_arg_expr = self.import_expr(arg_expr)?;
            final_expr = lambda::Expr::apply(final_expr, imported_arg_expr);
        }
        Ok(final_expr)
    }

    fn import_let(
        &mut self,
        var_name: &VarName,
        def_expr: &syntax::Expr,
        body_expr: &syntax::Expr,
    ) -> Result<lambda::Expr, Error> {
        let block_recursion = !allow_recursion(def_expr);
        let def_expr = self.with_var(var_name, block_recursion, |ctx| ctx.import_expr(def_expr))?;
        let body_expr = self.with_var(var_name, false, |ctx| ctx.import_expr(body_expr))?;
        Ok(lambda::Expr::let_expr(
            var_name.clone(),
            def_expr,
            body_expr,
        ))
    }

    fn import_tuple(&mut self, elements: &[syntax::Expr]) -> Result<lambda::Expr, Error> {
        let imported_elements = elements
            .iter()
            .map(|e| self.import_expr(e))
            .collect::<Result<Vec<lambda::Expr>, Error>>()?;
        Ok(lambda::Expr::tuple(imported_elements))
    }

    fn import_lambda(
        &mut self,
        param_names: &[VarName],
        body_expr: &syntax::Expr,
    ) -> Result<lambda::Expr, Error> {
        if param_names.is_empty() {
            self.import_expr(body_expr)
        } else {
            let var_name = &param_names[0];
            let inner_expr = self.with_var(var_name, false, |ctx| {
                ctx.import_lambda(&param_names[1..], body_expr)
            })?;
            Ok(lambda::Expr::lambda(var_name.clone(), inner_expr))
        }
    }

    fn import_if(
        &mut self,
        branches: &[syntax::IfBranch],
        else_expr: &syntax::Expr,
    ) -> Result<lambda::Expr, Error> {
        let mut final_expr = self.import_expr(else_expr)?;
        for branch in branches.iter().rev() {
            let cond_expr = self.import_expr(&branch.cond_expr)?;
            let consequent_expr = self.import_expr(&branch.consequent_expr)?;
            final_expr = lambda::Expr::if_then_else(cond_expr, consequent_expr, final_expr)
        }
        Ok(final_expr)
    }

    fn with_var<X, F>(
        &mut self,
        var_name: &VarName,
        block_recursion: bool,
        inner: F,
    ) -> Result<X, Error>
    where
        F: Fn(&mut Self) -> Result<X, Error>,
    {
        // FIXME: If we wanted to do checking for shadowing, this is where it
        // should go.
        let old_height = self.locals.len();
        self.locals.push(VarEntry {
            var_name: var_name.clone(),
            block_recursion,
        });
        let rx = inner(self);
        self.locals.truncate(old_height);
        rx
    }
}

/* Should we allow recursion for expressions defined using the indicated
syntax? (Generally, we only allow recursion if the definition is a lambda.) */

fn allow_recursion(expr: &syntax::Expr) -> bool {
    use syntax::Expr;
    match expr {
        Expr::Parens(sub_expr) => allow_recursion(sub_expr),
        Expr::Lambda(_) => true,
        Expr::Var(_) => false,
        Expr::Const(_) => true,
        Expr::Apply(_) => false,
        Expr::IfThenElse(_) => false,
        Expr::Let(_) => false,
        Expr::Do(_) => false,
        Expr::Tuple(_) => false,
        Expr::Unit => false,
    }
}

impl<'e, E: EnvLookup> Context<'e, E> {
    fn import_type_expr(&self, type_expr: &syntax::TypeExpr) -> Result<lambda::TypeExpr, Error> {
        use syntax::TypeExpr;
        match type_expr {
            TypeExpr::Unit => Ok(lambda::TypeExpr::unit()),
            TypeExpr::Parens(sub_type_expr) => self.import_type_expr(sub_type_expr),
            TypeExpr::Named(type_name) => Ok(lambda::TypeExpr::Named(type_name.clone())),
            TypeExpr::Var(type_var_name) => Ok(lambda::TypeExpr::Var(type_var_name.clone())),
            TypeExpr::Func(type_expr_func) => {
                let imported_param_type_expr =
                    self.import_type_expr(&type_expr_func.param_type_expr)?;
                let imported_result_type_expr =
                    self.import_type_expr(&type_expr_func.result_type_expr)?;
                Ok(lambda::TypeExpr::func(
                    imported_param_type_expr,
                    imported_result_type_expr,
                ))
            }
            TypeExpr::Tuple(element_type_exprs) => {
                let imported_type_exprs = element_type_exprs
                    .iter()
                    .map(|te| self.import_type_expr(te))
                    .collect::<Result<Vec<lambda::TypeExpr>, Error>>()?;
                Ok(lambda::TypeExpr::tuple(imported_type_exprs))
            }
            TypeExpr::Apply(type_expr_apply) => {
                let mut result_type_expr =
                    self.import_type_expr(&type_expr_apply.constructor_type_expr)?;
                for arg_type_expr in &type_expr_apply.arg_type_exprs {
                    let imported_arg_type_expr = self.import_type_expr(arg_type_expr)?;
                    result_type_expr =
                        lambda::TypeExpr::apply(result_type_expr, imported_arg_type_expr);
                }
                Ok(result_type_expr)
            }
        }
    }
}
