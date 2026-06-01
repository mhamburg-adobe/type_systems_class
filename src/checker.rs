/* Type Checker */

use crate::lambda::{Expr, TypeDecl, TypeDeclExpr};
use crate::names::{TypeName, TypeVarName, VarName};
use std::rc::Rc;

// FIXME: This may have issues with skolem escape. That said, there are two
// ways for it to escape: Via a return value or via being unified with an
// instance that is reachable from outside the scope.
//
// We can either reveal a skolem by creating a path through inference
// variables from an inference variable outside the skolems scope through
// inference resolution OR we can return a type with a skolem constant
// across a skolem scope. The easiest way to prevent that would be to
// prohibit returning anything across the scope.

pub enum Error {
    NotAFunction(TypeInstanceExpr),
    NotATuple(TypeInstanceExpr),
    TupleSizeMismatch { want: usize, have: usize },
    IllegalRecursion(VarName),
    Internal(InternalError),
}

/* The following errors should not happen and should in theory be eligible for
handling with panics. That said, this code has been written to clean up and
we can just fail to complete the computation and report the error. With more
testing experience, it may be worthwhile to convert these into panics. */
pub enum InternalError {
    NotYetImplemented,
    VariableNotFound(VarName),
    NoReplacementForTypeVariable(TypeVarName),
}

pub fn check_value_definition<E>(
    env: E,
    name: VarName,
    opt_type_decl: Option<&TypeDecl>,
    def_expr: &Expr,
) -> Result<TypeDecl, Error> {
    let mut ctx = Context::new(env);
    match opt_type_decl {
        Some(type_decl) => {
            let variable_type = if allow_recursion(def_expr) {
                VariableType::RootDecl(type_decl.clone().into())
            } else {
                VariableType::IllegalRecursion
            };
            ctx.with_var(&name, variable_type, |inner_ctx| {
                inner_ctx.with_skolemized_type_decl(
                    type_decl,
                    |innermost_ctx, skolemized_type_expr| {
                        innermost_ctx.check_expr(&skolemized_type_expr, def_expr)
                    },
                )?;
                Ok(type_decl.clone())
            })
        }
        None => {
            let inference_variable = ctx.create_inference_variable();
            let variable_type = if allow_recursion(def_expr) {
                VariableType::Instance(inference_variable.clone())
            } else {
                VariableType::IllegalRecursion
            };
            ctx.with_var(&name, variable_type, |inner_ctx| {
                let inferred_type = inner_ctx.check_expr(&inference_variable, def_expr)?;
                let declared_type = inner_ctx.generalize_type_instance(&inference_variable)?;
                Ok(declared_type)
            })
        }
    }
}

#[derive(Clone)]
enum TypeInstanceExpr {
    Inference,
    Skolem,
    Named(TypeName),
    Unit,
    Bool,
    Tuple(Rc<[TypeInstanceExpr]>),
    Apply(Rc<ApplyTypeExpr<TypeInstanceExpr>>),
    Func(Rc<FuncTypeExpr<TypeInstanceExpr>>),
}

#[derive(Clone)]
struct ApplyTypeExpr<RootTypeExpr: Clone> {
    constructor_type_expr: RootTypeExpr,
    arg_type_expr: RootTypeExpr,
}

#[derive(Clone)]
struct FuncTypeExpr<RootTypeExpr: Clone> {
    param_type_expr: RootTypeExpr,
    result_type_expr: RootTypeExpr,
}

impl TypeInstanceExpr {
    fn import_named(type_name: &TypeName ) -> Self {
        if type_name.is("Bool") { Self::Bool } else { Self::Named(type_name.clone())}
    }
    
    fn func(param_type_expr: Self, result_type_expr: Self) -> Self {
        Self::Func(
            FuncTypeExpr {
                param_type_expr,
                result_type_expr,
            }
            .into(),
        )
    }

    fn apply(constructor_type_expr: Self, arg_type_expr: Self) -> Self {
        Self::Apply(
            ApplyTypeExpr {
                constructor_type_expr,
                arg_type_expr,
            }
            .into(),
        )
    }

    fn tuple(element_type_exprs: Vec<Self>) -> Self {
        Self::Tuple(element_type_exprs.into())
    }
}

/* LocalTypeDeclExpr is the same as TypeInstanceExpr but adds support for type variables.
We use this to define types for local variables. */
#[derive(Clone)]
enum LocalTypeDeclExpr {
    Inference,
    Skolem,
    Named(TypeName),
    Unit,
    Tuple(Rc<[LocalTypeDeclExpr]>),
    Apply(Rc<ApplyTypeExpr<LocalTypeDeclExpr>>),
    Func(Rc<FuncTypeExpr<LocalTypeDeclExpr>>),
    TypeVar(TypeVarName),
}

/* We store a TypeDecl as a list of type variable names and  a TypeDeclExpr. The list
of names should cover all of the free variables named in the TypeDeclExpr. We use
an Rc rather than a Box around the type variable name list to make these cheap to
copy. The logic at the lambda structure level is that these types are generally
not copied and hence we use boxes. Here we know we will likely copy the values
and reuse them in various ways as we reference variables repeatedly, so we make
them cheap to copy. */

#[derive(Clone)]
struct LocalTypeDecl {
    opt_type_vars: Option<Rc<[TypeVarName]>>,
    type_decl_expr: LocalTypeDeclExpr,
}

#[derive(Clone)]
enum VariableType {
    Instance(TypeInstanceExpr),
    LocalDecl(LocalTypeDecl),
    // We can also use a non-local TypeDecl for the root type (for the cases where we
    // are evaluating a possibly recursive value).
    RootDecl(Rc<TypeDecl>),
    IllegalRecursion,
}

struct Context<E> {
    env: E,
    vars: Vec<(VarName, VariableType)>,
}

impl<E> Context<E> {
    fn new(env: E) -> Self {
        Self {
            env,
            vars: Vec::with_capacity(16),
        }
    }

    /* The following operations work with lambda::TypeDecl type declarations. */

    /* We can skolemize a lambda::TypeDecl. This generates skolems for the variables quantified
    in the type decl and adds those skolems to the activation stack. Generally this is handled
    at the outermost level. Because it returns (), it does not allow leakage of the new skolems. */

    fn with_skolemized_type_decl<F>(&mut self, type_decl: &TypeDecl, inner: F) -> Result<(), Error>
    where
        F: FnOnce(&mut Self, TypeInstanceExpr) -> Result<(), Error>,
    {
        Err(Error::Internal(InternalError::NotYetImplemented))
    }

    /* We can also instantiate type declaration. This will ignore the contents of the type
    variable stack since it is primarily intended for use with references to values from beyond
    the expression being analyzed. */

    fn instantiate_type_decl(&self, type_decl: &TypeDecl) -> Result<TypeInstanceExpr, InternalError> {
        let variable_replacements = type_decl
            .opt_type_vars
            .as_deref()
            .unwrap_or_default()
            .iter()
            .map(|var_name| (var_name.clone(), self.create_inference_variable()))
            .collect::<Vec<(TypeVarName, TypeInstanceExpr)>>();
        do_instantiate_type_decl_expr(&type_decl.type_decl_expr, &variable_replacements)
    }

    /* We can also go the other way. This should only be used at the top level of the logic
    as it assumes all type inference variable binding is complete. It will generate type
    variables for any unresolved inference variables since these can apparently be
    instantiates with any typ4. */

    fn generalize_type_instance(
        &mut self,
        instance_type: &TypeInstanceExpr,
    ) -> Result<TypeDecl, Error> {
        Err(Error::Internal(InternalError::NotYetImplemented))
    }

    /* We can also convert a lambda::TypeDecl into a LocalTypeDecl replacing any type
    variables already in scope with their current binding. */

    fn import_type_decl(&self, type_decl: &TypeDecl) -> Result<LocalTypeDecl, Error> {
        Err(Error::Internal(InternalError::NotYetImplemented))
    }

    /* Take a local type decl and convert it int a type instance by skolemizing the
    type variables referenced in the type decl and pushing them onto the type variable
    stack. The stack will be cleaned up when we exit. Because the inner function returns
    () if it succeeds, we cannot have any skolem leakage through this function. */

    fn with_skolemized_local_type_decl<F>(
        &mut self,
        type_decl: &LocalTypeDecl,
        inner: F,
    ) -> Result<(), Error>
    where
        F: FnOnce(&mut Self, TypeInstanceExpr) -> Result<(), Error>,
    {
        Err(Error::Internal(InternalError::NotYetImplemented))
    }

    /* When we reference a variable defined by a local type declaration, we can instantiate it. */

    fn instantiate_local_type_decl(
        &mut self,
        local_type_decl: &LocalTypeDecl,
    ) -> Result<TypeInstanceExpr, InternalError> {
        let variable_replacements = local_type_decl
            .opt_type_vars
            .as_deref()
            .unwrap_or_default()
            .iter()
            .map(|var_name| (var_name.clone(), self.create_inference_variable()))
            .collect::<Vec<(TypeVarName, TypeInstanceExpr)>>();
        do_instantiate_local_type_decl_expr(&local_type_decl.type_decl_expr, &variable_replacements)
    }

    /* We now have the pieces we need in order to handle variable instantiation. */

    fn instantiate_var(&mut self, var_name: &VarName) -> Result<TypeInstanceExpr, Error> {
        // Ugh: We use cloned below to get the borrow checker to stop thinking
        // that self is in use. If we just leave opt_var_type as a reference,
        // then it could be a reference inside self which means that it is
        // unsafe to then do a mutable borrow on self in the local declaration
        // case.
        let opt_var_type = self
            .vars
            .iter()
            .rev()
            .find(|(vname, _)| vname == var_name)
            .map(|(_, vtype)| vtype)
            .cloned();
        match opt_var_type {
            None => Err(Error::Internal(InternalError::VariableNotFound(
                var_name.clone(),
            ))),
            Some(VariableType::Instance(instance)) => Ok(instance),
            Some(VariableType::LocalDecl(local_type_decl)) => self
                .instantiate_local_type_decl(&local_type_decl)
                .map_err(Error::Internal),
            Some(VariableType::RootDecl(type_decl)) => self.instantiate_type_decl(&type_decl).map_err(Error::Internal),
            Some(VariableType::IllegalRecursion) => Err(Error::IllegalRecursion(var_name.clone())),
        }
    }

    fn instantiate_const(&mut self, type_name: &TypeName) -> TypeInstanceExpr {
        TypeInstanceExpr::import_named(type_name)
    }

    fn infer_expr(&mut self, expr: &Expr) -> Result<TypeInstanceExpr, Error> {
        use crate::lambda::Expr as E;
        match expr {
            E::Var(var_name) => self.instantiate_var(var_name),
            E::Const(type_name) => Ok(self.instantiate_const(type_name)),
            E::Global(_, type_decl) => self.instantiate_type_decl(type_decl).map_err(Error::Internal),
            E::Unit => Ok(TypeInstanceExpr::Unit),
            E::Tuple(element_exprs) => self.infer_tuple(element_exprs),
            E::Apply(apply_expr) => self.infer_apply(&apply_expr.fn_expr, &apply_expr.arg_expr),
            E::Lambda(lambda_expr) => {
                self.infer_lambda(&lambda_expr.var_name, &lambda_expr.body_expr)
            }
            E::IfThenElse(if_expr) => self.infer_if_then_else(
                &if_expr.cond_expr,
                &if_expr.consequent_expr,
                &if_expr.alternative_expr,
            ),
            E::LetVar(let_var_expr) => self.infer_let_var(
                &let_var_expr.var_name,
                &let_var_expr.opt_type_decl,
                &let_var_expr.def_expr,
                &let_var_expr.body_expr,
            ),
            /* Fallback: Unused
            _ => {
                let inference_var = self.create_inference_variable();
                self.check_expr(&inference_var, expr)?;
                Ok(inference_var)
            }
            */
        }
    }

    fn check_expr(&mut self, want_type_expr: &TypeInstanceExpr, expr: &Expr) -> Result<(), Error> {
        use crate::lambda::Expr as E;
        match expr {
            // The first batch of types is all based on instantiation. So, we use infer
            // to instantiate and then we check.
            E::Var(..) | E::Global(..) | E::Const(..) | E::Unit => {
                let inferred_type = self.infer_expr(expr)?;
                self.check_type(want_type_expr, &inferred_type)
            }
            E::Tuple(element_exprs) => self.check_tuple(want_type_expr, element_exprs),
            E::IfThenElse(if_expr) => self.check_if_then_else(
                want_type_expr,
                &if_expr.cond_expr,
                &if_expr.consequent_expr,
                &if_expr.alternative_expr,
            ),
            E::Apply(apply_expr) => {
                self.check_apply(want_type_expr, &apply_expr.fn_expr, &apply_expr.arg_expr)
            }
            E::Lambda(lambda_expr) => self.check_lambda(
                want_type_expr,
                &lambda_expr.var_name,
                &lambda_expr.body_expr,
            ),
            E::LetVar(let_var_expr) => self.check_let_var(
                want_type_expr,
                &let_var_expr.var_name,
                &let_var_expr.opt_type_decl,
                &let_var_expr.def_expr,
                &let_var_expr.body_expr,
            ),
        }
    }

    fn check_tuple(
        &mut self,
        want_type_expr: &TypeInstanceExpr,
        element_exprs: &[Expr],
    ) -> Result<(), Error> {
        // Split the want type into element types and check them
        let element_type_exprs = self.split_tuple(element_exprs.len(), want_type_expr.clone())?;
        // Check each element. split_tuple should have ensured that the counts match.
        assert!(element_exprs.len() == element_type_exprs.len());
        for (expr, type_expr) in element_exprs.iter().zip(element_type_exprs.iter()) {
            self.check_expr(type_expr, expr)?;
        }
        // If successful, report it
        Ok(())
    }

    fn infer_apply(&mut self, fn_expr: &Expr, arg_expr: &Expr) -> Result<TypeInstanceExpr, Error> {
        // Infer the function type
        let fn_type_expr = self.infer_expr(fn_expr)?;
        // It needs to split into the requisite parts to be a function
        let (param_type_expr, result_type_expr) = self.split_function(fn_type_expr)?;
        // Now, we can check the arg expression against the param type expr
        self.check_expr(&param_type_expr, arg_expr)?;
        // The result is result_type_expr
        Ok(result_type_expr)
    }

    fn check_apply(
        &mut self,
        want_type_expr: &TypeInstanceExpr,
        fn_expr: &Expr,
        arg_expr: &Expr,
    ) -> Result<(), Error> {
        // Infer the function type
        let fn_type_expr = self.infer_expr(fn_expr)?;
        // It needs to split into the requisite parts to be a function
        let (param_type_expr, result_type_expr) = self.split_function(fn_type_expr)?;
        // arg expr needs to satisfy the param type. If arg_expr is a lambda, then we want
        // to do as much reasoning first before processing the lambda.
        // FIXME: Note: That this will cause trouble if we need type information when
        // evaluating the argument. We should probably always prefer to evaluate arguments
        // with type declarations first.
        match arg_expr {
            Expr::Lambda(_) => {
                self.check_type(want_type_expr, &result_type_expr)?;
                self.check_expr(&param_type_expr, arg_expr)
            }
            _ => {
                self.check_expr(&param_type_expr, arg_expr)?;
                self.check_type(want_type_expr, &result_type_expr)
            }
        }
    }

    fn infer_tuple(&mut self, element_exprs: &[Expr]) -> Result<TypeInstanceExpr, Error> {
        let inferred_element_type_exprs = element_exprs
            .iter()
            .map(|element_expr| self.infer_expr(element_expr))
            .collect::<Result<Vec<TypeInstanceExpr>, Error>>()?;
        Ok(TypeInstanceExpr::tuple(inferred_element_type_exprs))
    }

    fn check_if_then_else(
        &mut self,
        want_type_expr: &TypeInstanceExpr,
        condition_expr: &Expr,
        consequent_expr: &Expr,
        alternative_expr: &Expr,
    ) -> Result<(), Error> {
        self.check_bool(condition_expr)?;
        self.check_expr(want_type_expr, consequent_expr)?;
        self.check_expr(want_type_expr, alternative_expr)
    }

    fn infer_if_then_else(
        &mut self,
        condition_expr: &Expr,
        consequent_expr: &Expr,
        alternative_expr: &Expr,
    ) -> Result<TypeInstanceExpr, Error> {
        self.check_bool(condition_expr)?;
        let then_type_expr = self.infer_expr(consequent_expr)?;
        self.check_expr(&then_type_expr, alternative_expr)?;
        Ok(then_type_expr)
    }

    fn check_lambda(
        &mut self,
        want_type_expr: &TypeInstanceExpr,
        var_name: &VarName,
        body_expr: &Expr,
    ) -> Result<(), Error> {
        let (param_type_expr, result_type_expr) = self.split_function(want_type_expr.clone())?;
        self.with_var(var_name, VariableType::Instance(param_type_expr), |ctx| {
            ctx.check_expr(&result_type_expr, body_expr)
        })
    }

    fn infer_lambda(
        &mut self,
        var_name: &VarName,
        body_expr: &Expr,
    ) -> Result<TypeInstanceExpr, Error> {
        let param_type_expr = self.create_inference_variable();
        let result_type_expr = self.with_var(
            var_name,
            VariableType::Instance(param_type_expr.clone()),
            |ctx| ctx.infer_expr(body_expr),
        )?;
        Ok(TypeInstanceExpr::func(param_type_expr, result_type_expr))
    }

    fn check_let_var(
        &mut self,
        want_type_expr: &TypeInstanceExpr,
        var_name: &VarName,
        opt_type_decl: &Option<TypeDecl>,
        def_expr: &Expr,
        body_expr: &Expr,
    ) -> Result<(), Error> {
        let body_var_type = self.check_let_var_def(var_name, opt_type_decl, def_expr)?;
        self.with_var(&var_name, body_var_type, |ctx| {
            ctx.check_expr(want_type_expr, body_expr)
        })
    }

    fn infer_let_var(
        &mut self,
        var_name: &VarName,
        opt_type_decl: &Option<TypeDecl>,
        def_expr: &Expr,
        body_expr: &Expr,
    ) -> Result<TypeInstanceExpr, Error> {
        let body_var_type = self.check_let_var_def(var_name, opt_type_decl, def_expr)?;
        self.with_var(&var_name, body_var_type, |ctx| ctx.infer_expr(body_expr))
    }

    /* Check the type for a let var definition returning the variable type to use
    in the body. */

    fn check_let_var_def(
        &mut self,
        var_name: &VarName,
        opt_type_decl: &Option<TypeDecl>,
        def_expr: &Expr,
    ) -> Result<VariableType, Error> {
        match &opt_type_decl {
            Some(type_decl) => {
                let local_type_decl = self.import_type_decl(type_decl)?;
                let body_var_type = VariableType::LocalDecl(local_type_decl.clone().into());
                let def_var_type = if allow_recursion(def_expr) {
                    body_var_type.clone()
                } else {
                    VariableType::IllegalRecursion
                };
                // Process the definition.
                self.with_var(&var_name, def_var_type, |ctx| {
                    ctx.with_skolemized_local_type_decl(
                        &local_type_decl,
                        |ctx2, skolemized_type_expr| {
                            ctx2.check_expr(&skolemized_type_expr, def_expr)
                        },
                    )
                })?;
                // Process the body
                Ok(body_var_type)
            }
            None => {
                let inferred_var_type = self.create_inference_variable();
                let body_var_type = VariableType::Instance(inferred_var_type.clone());
                let def_var_type = if allow_recursion(def_expr) {
                    body_var_type.clone()
                } else {
                    VariableType::IllegalRecursion
                };
                self.with_var(&var_name, def_var_type, |ctx| {
                    ctx.check_expr(&inferred_var_type, def_expr)
                })?;
                Ok(body_var_type)
            }
        }
    }

    fn check_bool(&mut self, expr: &Expr) -> Result<(), Error> {
        self.check_expr(&TypeInstanceExpr::Bool, expr)
    }

    fn check_type(
        &mut self,
        want_type_expr: &TypeInstanceExpr,
        have_type_expr: &TypeInstanceExpr,
    ) -> Result<(), Error> {
        Err(Error::Internal(InternalError::NotYetImplemented))
    }

    fn with_var<F, X>(
        &mut self,
        var_name: &VarName,
        var_type: VariableType,
        inner: F,
    ) -> Result<X, Error>
    where
        F: FnOnce(&mut Self) -> Result<X, Error>,
    {
        let old_height = self.vars.len();
        self.vars.push((var_name.clone(), var_type));
        let rx = inner(self);
        self.vars.truncate(old_height);
        rx
    }

    fn create_inference_variable(&self) -> TypeInstanceExpr {
        TypeInstanceExpr::Inference
    }

    fn resolve_inference_variable(&self, resolution: TypeInstanceExpr) -> Result<(), Error> {
        Err(Error::Internal(InternalError::NotYetImplemented))
    }

    fn prune(&mut self, t: TypeInstanceExpr) -> TypeInstanceExpr {
        t
    }

    fn split_function(
        &mut self,
        fn_type_expr: TypeInstanceExpr,
    ) -> Result<(TypeInstanceExpr, TypeInstanceExpr), Error> {
        let pruned = self.prune(fn_type_expr);
        use TypeInstanceExpr as TIE;
        match pruned {
            TIE::Func(ft) => Ok((ft.param_type_expr.clone(), ft.result_type_expr.clone())),
            TIE::Inference => {
                let param_type_expr = self.create_inference_variable();
                let result_type_expr = self.create_inference_variable();
                let func_type_expr = TIE::func(param_type_expr.clone(), result_type_expr.clone());
                self.resolve_inference_variable(func_type_expr)?;
                Ok((param_type_expr, result_type_expr))
            }
            TIE::Named(_) | TIE::Apply(_) | TIE::Unit | TIE::Tuple(_) | TIE::Bool | TIE::Skolem => {
                Err(Error::NotAFunction(pruned))
            }
        }
    }

    fn split_tuple(
        &mut self,
        tuple_size: usize,
        tuple_expr: TypeInstanceExpr,
    ) -> Result<Rc<[TypeInstanceExpr]>, Error> {
        Err(Error::Internal(InternalError::NotYetImplemented))
    }
}

/* Instantatiate a TypeDeclExpr given replacements for the type variables */

fn do_instantiate_type_decl_expr(
    expr: &TypeDeclExpr,
    type_var_replacements: &[(VarName, TypeInstanceExpr)],
) -> Result<TypeInstanceExpr, InternalError> {
    use TypeDeclExpr as TDE;
    use TypeInstanceExpr as TIE;
    match expr {
        TDE::Unit => Ok(TIE::Unit),
        TDE::Named(type_name) => Ok(TIE::import_named(type_name)),
        TDE::Func(func_expr) => Ok(TIE::func(
            do_instantiate_type_decl_expr(&func_expr.param_type_decl_expr, type_var_replacements)?,
            do_instantiate_type_decl_expr(&func_expr.result_type_decl_expr, type_var_replacements)?,
        )),
        TDE::Apply(apply_expr) => Ok(TIE::apply(
            do_instantiate_type_decl_expr(
                &apply_expr.constructor_type_decl_expr,
                type_var_replacements,
            )?,
            do_instantiate_type_decl_expr(&apply_expr.arg_type_decl_expr, type_var_replacements)?,
        )),
        TDE::Tuple(elements) => {
            let type_instance_elements = elements
                .iter()
                .map(|element_expr| {
                    do_instantiate_type_decl_expr(element_expr, type_var_replacements)
                })
                .collect::<Result<Vec<TypeInstanceExpr>, InternalError>>()?;
            Ok(TIE::tuple(type_instance_elements))
        }
        TDE::TypeVar(type_var_name) => {
            let opt_replacement_entry = type_var_replacements
                .iter()
                .rev()
                .find(|(replacement_var_name, _)| replacement_var_name == type_var_name);
            match opt_replacement_entry {
                Some((_, replacement)) => Ok(replacement.clone()),
                None => Err(
                    InternalError::NoReplacementForTypeVariable(type_var_name.clone()),
                ),
            }
        }
    }
}

/* Similar instantiation for LocalTypeDecl. */

fn do_instantiate_local_type_decl_expr(
    expr: &LocalTypeDeclExpr,
    type_var_replacements: &[(VarName, TypeInstanceExpr)],
) -> Result<TypeInstanceExpr, InternalError> {
    use LocalTypeDeclExpr as LTDE;
    use TypeInstanceExpr as TIE;
    match expr {
        LTDE::Unit => Ok(TIE::Unit),
        LTDE::Inference => Ok(TIE::Inference),
        LTDE::Skolem => Ok(TIE::Skolem),
        LTDE::Named(type_name) => Ok(TIE::import_named(type_name)),
        LTDE::Func(func_expr) => Ok(TIE::func(
            do_instantiate_local_type_decl_expr(&func_expr.param_type_expr, type_var_replacements)?,
            do_instantiate_local_type_decl_expr(&func_expr.result_type_expr, type_var_replacements)?,
        )),
        LTDE::Apply(apply_expr) => Ok(TIE::apply(
            do_instantiate_local_type_decl_expr(
                &apply_expr.constructor_type_expr,
                type_var_replacements,
            )?,
            do_instantiate_local_type_decl_expr(&apply_expr.arg_type_expr, type_var_replacements)?,
        )),
        LTDE::Tuple(elements) => {
            let type_instance_elements = elements
                .iter()
                .map(|element_expr| {
                    do_instantiate_local_type_decl_expr(element_expr, type_var_replacements)
                })
                .collect::<Result<Vec<TypeInstanceExpr>, InternalError>>()?;
            Ok(TIE::tuple(type_instance_elements))
        }
        LTDE::TypeVar(type_var_name) => {
            let opt_replacement_entry = type_var_replacements
                .iter()
                .rev()
                .find(|(replacement_var_name, _)| replacement_var_name == type_var_name);
            match opt_replacement_entry {
                Some((_, replacement)) => Ok(replacement.clone()),
                None => Err(
                    InternalError::NoReplacementForTypeVariable(type_var_name.clone())),
            }
        }
    }
}

/* Do we want to allow recursive definitions for this variant on
definition expressions. */

fn allow_recursion(expr: &Expr) -> bool {
    use Expr as E;
    match expr {
        E::Lambda(..) => true,
        E::Apply(..) => false,
        E::IfThenElse(..) => false,
        E::LetVar(..) => false,
        E::Const(..) => false,
        E::Tuple(..) => false,
        E::Var(..) => false,
        E::Global(..) => false,
        E::Unit => false,
    }
}
