/* Type Checker */

use crate::lambda;
use crate::syntax::{TypeName, TypeVarName};
use crate::type_expr::TypeExpr;
use crate::type_logic;
use lambda::Expr;
use lambda::LocalName;
use std::rc::Rc;

/* We set up our error type based on an extension of the type logic. This way we can call into scoped logic
in the latter and pass back error messages from either that module or this one. If we want to hide this
externally, we could write a function to flip type_logic::Error<ErrorExt> into an error type that
puts these errors on top and puts the type_logic errors inside a selector -- presumably as
type_logic::Error<Never>.  */

pub type Error = type_logic::Error<ErrorExt>;
pub enum ErrorExt {
    IllegalRecursion(LocalName),
    Internal(InternalError),
}

/* The following errors should not happen and should in theory be eligible for
handling with panics. That said, this code has been written to clean up and
we can just fail to complete the computation and report the error. With more
testing experience, it may be worthwhile to convert these into panics. */
pub enum InternalError {
    NotYetImplemented,
    VariableNotFound(LocalName),
    NoReplacementForTypeVariable(TypeVarName),
    AttemptToReresolve,
    PruneShouldNotReportInferenceVariables,
}

/* The primary entry point checks a value definition. */

pub fn check_value_definition(
    value_name: &crate::syntax::ValueName,
    opt_type_decl: Option<&lambda::TypeDecl>,
    def_expr: &Expr,
) -> Result<lambda::TypeDecl, Error> {
    let mut ctx = Context::new();
    match opt_type_decl {
        Some(type_decl) => {
            let decl_type_expr = ctx.import_lexical_lambda_type_decl(type_decl);
            let variable_type = if allow_recursion(def_expr) {
                VariableType::Declaration(decl_type_expr.clone())
            } else {
                VariableType::IllegalRecursion
            };
            ctx.with_var(
                LocalName::from_value_name(value_name),
                variable_type,
                |inner_ctx| {
                    inner_ctx.with_skolemized_decl_type_expr(
                        &decl_type_expr,
                        |innermost_ctx, skolemized_type_expr| {
                            innermost_ctx
                                .check_expr(WantType::Check(skolemized_type_expr), def_expr)
                        },
                    )
                },
            )?;
            Ok(type_decl.clone())
        }
        None => {
            let local_name = LocalName::from_value_name(value_name);
            let inferred_variable_type_expr = if allow_recursion(def_expr) {
                let inference_variable = ctx.create_inference_variable_type_expr();
                ctx.with_var_check_expr_type(
                    local_name,
                    VariableType::Instance(inference_variable.clone()),
                    inference_variable.clone(),
                    def_expr,
                )?;
                inference_variable
            } else {
                ctx.with_var_infer_expr_type(local_name, VariableType::IllegalRecursion, def_expr)?
            };
            Ok(ctx
                .type_logic_context
                .get_mut()
                .generalize_type_instance(&inferred_variable_type_expr))
        }
    }
}

/* When we are reasoning about types, we use type expressions extended
with inference variables and skolem constants. Inference variables
represent types to be solved for. Skolem constants represent specific
but unknown types. These have no (free) type variables. */

use type_logic::{MetaVar, MetaVarTypeExpr, UnresolvedInference};

/* Declarations can also include type variables to be filled in when
checking or instantiating the declaration. */

type DeclTypeExpr = TypeExpr<DeclExtension>;

impl DeclTypeExpr {
    fn type_var(tv_name: &TypeVarName) -> Self {
        DeclTypeExpr::ext(DeclExtension::TypeVar(tv_name.clone()))
    }
}

#[derive(Clone)]
enum DeclExtension {
    TypeVar(TypeVarName),
    MetaVar(MetaVar),
}

/* Most of our checking handles both a check path and an inference path. They
use much the same logic but the inference path potentially exploits the fact
that we have no type to check against. */

enum WantType {
    Infer(UnresolvedInference),
    Check(MetaVarTypeExpr),
}

/* Convert a want type info a type expression we could later check against.
This consumes the want type because we may need to consume an unresolved
inference. */

impl WantType {
    fn convert_to_type_expr(self) -> MetaVarTypeExpr {
        match self {
            WantType::Infer(unresolved_inference) => {
                unresolved_inference.convert_to_inference_variable_type_expr()
            }
            WantType::Check(type_expr) => type_expr,
        }
    }
}

/* We need booleans when checking if/then/else expressions. */

fn bool_type_expr() -> MetaVarTypeExpr {
    TypeExpr::named(&TypeName::new("Bool"))
}

/* Local variable types can be declared in a variety of ways depending on
whether we  are inferring them, have already resolved a type, or they are
signaling an illegal recursion. */

#[derive(Clone)]
enum VariableType {
    Instance(MetaVarTypeExpr),
    Declaration(DeclTypeExpr),
    IllegalRecursion,
}

/*
    UnsafeCell and Related Code

    We want to put a type logic context inside the checker context. In fact, at one time, they
    were one and the same but that intermixed a lot of other code. Keeping them separate allows
    the type logic and related type structures to be kept to a much smaller, cleaner
    piece of code.

    The problem is that we have scoped operations like increasing the scope depth in the type logic
    context. The cleanest way to manage that logic is to pass a closure to be executed between
    the setup and teardown logic. In fact, you can see this happening in type_logic::Context::with_nested_scope
    and type_logic::Context::with_unresolved_inference. But then we want to execute logic that
    references the entire mutable checker context and not just the type logic context. At this,
    the borrow checker throws a hissy fit.

    The solution is to use a little bit of unsafe code. UnsafeCell sets the type logic context
    embedding for use in this way and when we do use it, we bypass the borrow checker when we
    pass down to the scope logic for the type logic context. This works because we the callback
    is giving us back the mutable type logic context thereby essentially making the entire
    checker context available while we are executing the actual callback.
*/

struct Context {
    type_logic_context: std::cell::UnsafeCell<type_logic::Context>,
    vars: Vec<(LocalName, VariableType)>,
    type_vars: Vec<(TypeVarName, MetaVar)>,
}

impl Context {
    fn new() -> Self {
        Self {
            type_logic_context: type_logic::Context::new().into(),
            vars: Vec::with_capacity(16),
            type_vars: Vec::with_capacity(16),
        }
    }

    /* Find the instance extension being used to represent the type variable. */
    fn find_type_var_rep(
        &self,
        base_height: usize,
        type_var_name: &TypeVarName,
    ) -> Option<MetaVar> {
        self.type_vars[base_height..]
            .iter()
            .rev()
            .find(|(name, _)| name == type_var_name)
            .map(|(_, replacement)| replacement)
            .cloned()
    }

    /* We can also instantiate type declaration. This will ignore the contents of the type
    variable stack since it is primarily intended for use with references to values from beyond
    the expression being analyzed. */

    fn instantiate_global_lambda_type_decl(
        &mut self,
        type_decl: &lambda::TypeDecl,
    ) -> MetaVarTypeExpr {
        let local_decl_type_expr = self.import_global_lambda_type_decl(type_decl);
        self.instantiate_decl_type_expr(&local_decl_type_expr)
    }

    /* We can also go the other way. This should only be used at the top level of the logic
    as it assumes all type inference variable binding is complete. It will generate type
    variables for any unresolved inference variables since these can apparently be
    instantiates with any typ4. */

    /* We can convert a global lambda::TypeDecl by just bringing the type variables over. */

    fn import_global_lambda_type_decl(&self, type_decl: &lambda::TypeDecl) -> DeclTypeExpr {
        type_decl
            .type_decl_expr
            .map(&mut |lambda::TVar(type_var_name)| DeclExtension::TypeVar(type_var_name.clone()))
    }

    /* We can also convert a lexical lambda::TypeDecl into a DeclTypeExpr replacing any type
    variables already in scope with their current binding. */

    fn import_lexical_lambda_type_decl(&self, type_decl: &lambda::TypeDecl) -> DeclTypeExpr {
        type_decl
            .type_decl_expr
            .map(
                &mut |lambda::TVar(type_var_name)| match self.find_type_var_rep(0, type_var_name) {
                    Some(instance_extension) => DeclExtension::MetaVar(instance_extension.clone()),
                    None => DeclExtension::TypeVar(type_var_name.clone()),
                },
            )
    }

    /* Take a local type decl and convert it int a type instance by skolemizing the
    type variables referenced in the type decl and pushing them onto the type variable
    stack. The stack will be cleaned up when we exit. Because the inner function returns
    () if it succeeds, we cannot have any skolem leakage through this function. */

    fn with_skolemized_decl_type_expr<F>(
        &mut self,
        decl_type_expr: &DeclTypeExpr,
        inner: F,
    ) -> Result<(), Error>
    where
        F: FnOnce(&mut Self, MetaVarTypeExpr) -> Result<(), Error>,
    {
        // Remember the type vars stack height and skolem scope so we can reset them
        let old_type_vars_height = self.type_vars.len();
        // See notes about unsafe logic and scoped operations
        let type_logic_context = unsafe { &mut *self.type_logic_context.get() };
        type_logic_context.with_nested_scope(|_| {
            // Generate a skolemized version of the declared type expression generating new
            // skolems for each type variable we encounter, pushing the new skolems onto the
            // type vars stack, and only generating instances once.
            let skolemized_type_expr: MetaVarTypeExpr = decl_type_expr.map(&mut |ex| match ex {
                DeclExtension::MetaVar(mv) => mv.clone(),
                DeclExtension::TypeVar(type_var_name) => {
                    let option_rep = self.find_type_var_rep(old_type_vars_height, type_var_name);
                    match option_rep {
                        Some(rep_type_instance) => rep_type_instance.clone(),
                        None => {
                            let sk = self
                                .type_logic_context
                                .get_mut()
                                .create_skolem(type_var_name.clone());
                            self.type_vars.push((type_var_name.clone(), sk.clone()));
                            sk
                        }
                    }
                }
            });
            // Run inner.
            let rx = inner(self, skolemized_type_expr);
            // Reset the type vars state.
            self.type_vars.truncate(old_type_vars_height);
            rx
        })
    }

    /* When we reference a variable referenced within a lexical type declaration expression, we
    instantiate it as a fresh inference variable. Since these variables are not in scope — the
    inference variables bubble up — they do not extend the set of type variable mappings in scope.
    Since we reference the in scope variables as part of converting lambda type decls into lexical type
    decls, we do not need to check those either at this point. */

    fn instantiate_decl_type_expr(&mut self, decl_type_expr: &DeclTypeExpr) -> MetaVarTypeExpr {
        let mut variable_replacements: Vec<(TypeVarName, MetaVar)> = Vec::new();
        decl_type_expr.map(&mut |ex| match ex {
            DeclExtension::TypeVar(type_var_name) => {
                let opt_replacement = variable_replacements
                    .iter()
                    .rev()
                    .find(|(name, _)| name == type_var_name)
                    .map(|(_, replacement)| replacement);
                match opt_replacement {
                    Some(rep) => rep.clone(),
                    None => {
                        let rep = self.create_inference_metavar();
                        variable_replacements.push((type_var_name.clone(), rep.clone()));
                        rep
                    }
                }
            }
            DeclExtension::MetaVar(mvar) => mvar.clone(),
        })
    }

    /* We now have the pieces we need in order to handle variable instantiation. */

    fn instantiate_local(&mut self, local_name: &LocalName) -> Result<MetaVarTypeExpr, Error> {
        // Ugh: We use cloned below to get the borrow checker to stop thinking
        // that self is in use. If we just leave opt_var_type as a reference,
        // then it could be a reference inside self which means that it is
        // unsafe to then do a mutable borrow on self in the local declaration
        // case.
        let opt_var_type = self
            .vars
            .iter()
            .rev()
            .find(|(lname, _)| lname == local_name)
            .map(|(_, lv_type)| lv_type)
            .cloned();
        match opt_var_type {
            None => Err(Error::Ext(ErrorExt::Internal(
                InternalError::VariableNotFound(local_name.clone()),
            ))),
            Some(VariableType::Instance(instance)) => Ok(instance),
            Some(VariableType::Declaration(decl_type_expr)) => {
                Ok(self.instantiate_decl_type_expr(&decl_type_expr))
            }
            Some(VariableType::IllegalRecursion) => {
                Err(Error::Ext(ErrorExt::IllegalRecursion(local_name.clone())))
            }
        }
    }

    fn instantiate_const(&mut self, type_name: &TypeName) -> MetaVarTypeExpr {
        MetaVarTypeExpr::named(type_name)
    }

    fn infer_expr_type(&mut self, expr: &Expr) -> Result<MetaVarTypeExpr, Error> {
        self.with_unresolved_inference(|inner_ctx, unresolved_inference| {
            inner_ctx.check_expr(WantType::Infer(unresolved_inference), expr)
        })
    }

    fn check_expr_type(&mut self, expr_type: MetaVarTypeExpr, expr: &Expr) -> Result<(), Error> {
        self.check_expr(WantType::Check(expr_type), expr)
    }

    fn check_expr(&mut self, want_type: WantType, expr: &Expr) -> Result<(), Error> {
        use crate::lambda::Expr as E;
        match expr {
            E::Local(local_name) => {
                let instantiated = self.instantiate_local(local_name)?;
                self.check_type(want_type, instantiated)
            }
            E::Const(type_name) => {
                let instantiated = self.instantiate_const(type_name);
                self.check_type(want_type, instantiated)
            }
            E::Global(_, type_decl) => {
                let instantiated = self.instantiate_global_lambda_type_decl(type_decl);
                self.check_type(want_type, instantiated)
            }
            E::Unit => self.check_type(want_type, MetaVarTypeExpr::Unit),
            E::Tuple(element_exprs) => self.check_tuple(want_type, element_exprs),
            E::IfThenElse(if_expr) => {
                self.check_bool(&if_expr.cond_expr)?;
                let result_type_expr = want_type.convert_to_type_expr();
                self.check_expr_type(result_type_expr.clone(), &if_expr.consequent_expr)?;
                self.check_expr_type(result_type_expr, &if_expr.alternative_expr)
            }
            E::Apply(apply_expr) => {
                let param_type_expr = self.create_inference_variable_type_expr();
                let result_type_expr = want_type.convert_to_type_expr();
                let fn_type_expr = TypeExpr::func(param_type_expr.clone(), result_type_expr);
                self.check_expr_type(fn_type_expr, &apply_expr.fn_expr)?;
                self.check_expr_type(param_type_expr, &apply_expr.arg_expr)
            }
            E::Lambda(lambda_expr) => {
                self.check_lambda(want_type, &lambda_expr.param_name, &lambda_expr.body_expr)
            }
            E::LetVar(let_var_expr) => self.check_let_var(
                want_type,
                let_var_expr.var_name.clone(),
                &let_var_expr.opt_type_decl,
                &let_var_expr.def_expr,
                &let_var_expr.body_expr,
            ),
        }
    }

    fn check_tuple(&mut self, want_type: WantType, element_exprs: &[Expr]) -> Result<(), Error> {
        match want_type {
            WantType::Infer(unresolved_inference) => {
                let inferred_element_type_exprs = element_exprs
                    .iter()
                    .map(|element_expr| self.infer_expr_type(element_expr))
                    .collect::<Result<Vec<MetaVarTypeExpr>, Error>>()?;
                self.resolve_inference_variable(
                    unresolved_inference,
                    MetaVarTypeExpr::Tuple(inferred_element_type_exprs.into()),
                )
            }
            WantType::Check(want_type_expr) => {
                self.with_split_tuple(
                    element_exprs.len(),
                    &want_type_expr,
                    |inner_ctx, element_type_exprs| {
                        // Check each element. split_tuple should have ensured that the counts match.
                        assert!(element_exprs.len() == element_type_exprs.len());
                        for (expr, type_expr) in element_exprs.iter().zip(element_type_exprs.iter())
                        {
                            // We need to clone because we may not own the slice inside element_type_exprs.
                            inner_ctx.check_expr(WantType::Check(type_expr.clone()), expr)?;
                        }
                        // If successful, report it
                        Ok(())
                    },
                )
            }
        }
    }

    fn check_lambda(
        &mut self,
        want_type: WantType,
        param_name: &LocalName,
        body_expr: &Expr,
    ) -> Result<(), Error> {
        match want_type {
            WantType::Infer(unresolved_inference) => {
                // We create the param and result types and then use inference to fill them in.
                let param_type_expr = self.create_inference_variable_type_expr();
                let result_type_expr = self.with_var_infer_expr_type(
                    param_name.clone(),
                    VariableType::Instance(param_type_expr.clone()),
                    body_expr,
                )?;
                self.resolve_inference_variable(
                    unresolved_inference,
                    TypeExpr::func(param_type_expr, result_type_expr),
                )
            }
            WantType::Check(want_type_expr) => {
                // We split the want type as a function and then check its logic.
                self.with_split_function(
                    &want_type_expr,
                    |inner_ctx, param_type_expr, result_type_expr| {
                        inner_ctx.with_var_check_expr_type(
                            param_name.clone(),
                            VariableType::Instance(param_type_expr),
                            result_type_expr,
                            body_expr,
                        )
                    },
                )
            }
        }
    }

    fn check_let_var(
        &mut self,
        want_type: WantType,
        var_name: LocalName,
        opt_type_decl: &Option<lambda::TypeDecl>,
        def_expr: &Expr,
        body_expr: &Expr,
    ) -> Result<(), Error> {
        match opt_type_decl {
            Some(var_type_decl) => {
                let var_decl_type_expr = self.import_lexical_lambda_type_decl(var_type_decl);
                let body_var_type = VariableType::Declaration(var_decl_type_expr.clone());
                match want_type {
                    WantType::Infer(_) => {
                        // When inferring, we flow def to body.
                        self.check_declared_var(var_name.clone(), var_decl_type_expr, def_expr)?;
                        self.with_var_check_expr(var_name, body_var_type, want_type, body_expr)
                    }
                    WantType::Check(_) => {
                        // When checking we check the body before the def to make best use of the want_type.
                        self.with_var_check_expr(
                            var_name.clone(),
                            body_var_type,
                            want_type,
                            body_expr,
                        )?;
                        self.check_declared_var(var_name, var_decl_type_expr, def_expr)
                    }
                }
            }
            None => {
                match want_type {
                    WantType::Infer(_) => {
                        // Inferring both sides, so we proceed definition to body.
                        if allow_recursion(def_expr) {
                            // Recursive, so we need to create a variable type to share on both branches.
                            let var_type_expr = self.create_inference_variable_type_expr();
                            let var_type = VariableType::Instance(var_type_expr.clone());
                            self.with_var_check_expr_type(
                                var_name.clone(),
                                var_type.clone(),
                                var_type_expr.clone(),
                                def_expr,
                            )?;
                            self.with_var_check_expr(var_name, var_type, want_type, body_expr)
                        } else {
                            // Non-recursive, so we infer the type from the definition and pass it to the body side.
                            let var_type_expr = self.with_var_infer_expr_type(
                                var_name.clone(),
                                VariableType::IllegalRecursion,
                                def_expr,
                            )?;
                            self.with_var_check_expr(
                                var_name,
                                VariableType::Instance(var_type_expr),
                                want_type,
                                body_expr,
                            )
                        }
                    }
                    WantType::Check(_) => {
                        // We are going to check the body which creates information that will flow back to
                        // the definition via the variable type.
                        let var_type_expr = self.create_inference_variable_type_expr();
                        let body_var_type = VariableType::Instance(var_type_expr.clone());
                        let def_var_type = if allow_recursion(def_expr) {
                            body_var_type.clone()
                        } else {
                            VariableType::IllegalRecursion
                        };
                        self.with_var_check_expr(
                            var_name.clone(),
                            body_var_type,
                            want_type,
                            body_expr,
                        )?;
                        self.with_var_check_expr_type(
                            var_name,
                            def_var_type,
                            var_type_expr,
                            def_expr,
                        )
                    }
                }
            }
        }
    }

    fn with_var_check_expr(
        &mut self,
        var_name: LocalName,
        var_type: VariableType,
        want_type: WantType,
        expr: &Expr,
    ) -> Result<(), Error> {
        self.with_var(var_name, var_type, |inner_ctx| {
            inner_ctx.check_expr(want_type, expr)
        })
    }

    fn with_var_infer_expr_type(
        &mut self,
        var_name: LocalName,
        var_type: VariableType,
        expr: &Expr,
    ) -> Result<MetaVarTypeExpr, Error> {
        self.with_var(var_name, var_type, |inner_ctx| {
            inner_ctx.infer_expr_type(expr)
        })
    }

    fn with_var_check_expr_type(
        &mut self,
        var_name: LocalName,
        var_type: VariableType,
        expr_type: MetaVarTypeExpr,
        expr: &Expr,
    ) -> Result<(), Error> {
        self.with_var_check_expr(var_name, var_type, WantType::Check(expr_type), expr)
    }

    fn check_declared_var(
        &mut self,
        var_name: LocalName,
        decl_type: DeclTypeExpr,
        def_expr: &Expr,
    ) -> Result<(), Error> {
        let variable_type = if allow_recursion(def_expr) {
            VariableType::Declaration(decl_type.clone())
        } else {
            VariableType::IllegalRecursion
        };
        self.with_var(var_name, variable_type, |inner_ctx| {
            inner_ctx.with_skolemized_decl_type_expr(
                &decl_type,
                |inner_ctx2, skolemized_var_type_expr| {
                    inner_ctx2.check_expr(WantType::Check(skolemized_var_type_expr), def_expr)
                },
            )
        })
    }

    fn check_bool(&mut self, expr: &Expr) -> Result<(), Error> {
        self.check_expr(WantType::Check(bool_type_expr()), expr)
    }

    fn check_type(
        &mut self,
        want_type: WantType,
        have_type_expr: MetaVarTypeExpr,
    ) -> Result<(), Error> {
        match want_type {
            WantType::Infer(unresolved_inference) => {
                self.resolve_inference_variable(unresolved_inference, have_type_expr)
            }
            WantType::Check(want_type_expr) => self
                .type_logic_context
                .get_mut()
                .check_want_have(want_type_expr, have_type_expr),
        }
    }

    fn with_var<F, X>(
        &mut self,
        var_name: LocalName,
        var_type: VariableType,
        inner: F,
    ) -> Result<X, Error>
    where
        F: FnOnce(&mut Self) -> Result<X, Error>,
    {
        let old_height = self.vars.len();
        self.vars.push((var_name, var_type));
        let rx = inner(self);
        self.vars.truncate(old_height);
        rx
    }

    fn with_unresolved_inference<F>(&mut self, inner: F) -> Result<MetaVarTypeExpr, Error>
    where
        F: FnOnce(&mut Self, UnresolvedInference) -> Result<(), Error>,
    {
        // See notes above about our use of unsafe when using scoped operations for the
        // type logic context.
        let type_logic_context = unsafe { &mut *self.type_logic_context.get() };
        type_logic_context
            .with_unresolved_inference(|_, unresolved_inference| inner(self, unresolved_inference))
    }

    fn create_inference_metavar(&mut self) -> MetaVar {
        self.type_logic_context
            .get_mut()
            .create_inference_meta_var()
    }

    fn create_inference_variable_type_expr(&mut self) -> MetaVarTypeExpr {
        self.type_logic_context
            .get_mut()
            .create_inference_type_expr()
    }

    /* Resolve an unresolved inference variable thereby eating the unresolved inference. */

    fn resolve_inference_variable(
        &mut self,
        unresolved_inference: UnresolvedInference,
        resolution: MetaVarTypeExpr,
    ) -> Result<(), Error> {
        self.type_logic_context
            .get_mut()
            .resolve_inference(unresolved_inference, resolution)
    }

    /* Split a type instance expression into a parameter and a result type instance.
    If the input type instance is not a function or an unresolved inference variable,
    then we generate an error. */
    fn with_split_function<F>(
        &mut self,
        fn_type_expr: &MetaVarTypeExpr,
        inner: F,
    ) -> Result<(), Error>
    where
        F: FnOnce(&mut Self, MetaVarTypeExpr, MetaVarTypeExpr) -> Result<(), Error>,
    {
        let type_logic_context = unsafe { &mut *self.type_logic_context.get() };
        type_logic_context.with_split_function(fn_type_expr, |_, param_type_expr, result_type_expr|
                inner(self, param_type_expr, result_type_expr))
    }

    fn with_split_tuple<F>(
        &mut self,
        tuple_size: usize,
        tuple_type_expr: &MetaVarTypeExpr,
        inner: F,
    ) -> Result<(), Error>
    where
        F: FnOnce(&mut Self, Rc<[MetaVarTypeExpr]>) -> Result<(), Error>,
    {
        // FIXME: This should become with_split_tuple so that we don't have a problem with
        // receiving skolems from quantification.
        let elements = self
            .type_logic_context
            .get_mut()
            .split_tuple(tuple_size, tuple_type_expr)?;
        inner(self, elements)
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
        E::Local(..) => false,
        E::Global(..) => false,
        E::Unit => false,
    }
}
