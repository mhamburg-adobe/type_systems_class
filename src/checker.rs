/* Type Checker */

use crate::expr;
use crate::global_type_decl::GlobalTypeDecl;
use crate::names::{TypeName, ValueName};
use crate::pattern;
use crate::type_logic;
use expr::Expr;
use pattern::Pattern;
use std::rc::Rc;

/* We set up our error type based on an extension of the type logic. This way we can call into scoped logic
in the latter and pass back error messages from either that module or this one. If we want to hide this
externally, we could write a function to flip type_logic::Error<ErrorExt> into an error type that
puts these errors on top and puts the type_logic errors inside a selector -- presumably as
type_logic::Error<Never>.  */

pub type Error = type_logic::Error<ErrorExt>;

#[derive(Debug)]
pub enum ErrorExt {
    IllegalRecursion(ValueName),
    VariableNotFound(ValueName),
    LetUnitIsNonSensical,
}

/* We need to look up values in the global environment containing previously defined
value names etc. */

pub trait EnvLookup {
    fn lookup_global_value(&self, value_name: &ValueName) -> Option<Rc<GlobalTypeDecl>>;
}

/* The primary entry point checks a value definition. Note how this
parallels the simpler case for let expressions. */

// FIXME: We should revise this to handle mutual recursion via the pattern logic.
// That said, we have better parallel notion here which we may want to pursue.

pub fn check_value_definition<ENV: EnvLookup>(
    global_env: &ENV,
    value_name: &ValueName,
    opt_global_type_decl: Option<&GlobalTypeDecl>,
    def_expr: &Expr,
) -> Result<GlobalTypeDecl, Error> {
    let mut ctx = Context::new(global_env);

    match (opt_global_type_decl, allow_recursion(def_expr)) {
        (Some(global_type_decl), recursive) => {
            let local_type_decl =
                ctx.import_global_type_decl_as_lexical_type_decl(global_type_decl);
            let var_type = if recursive {
                VariableType::Declaration(local_type_decl.clone())
            } else {
                VariableType::IllegalRecursion
            };
            ctx.with_vars_check_expr_type_decl(
                vec![(value_name.clone(), var_type)],
                local_type_decl,
                def_expr,
            )?;
            Ok(global_type_decl.clone())
        }
        (None, false) => {
            let inferred_type = ctx.with_vars_infer_expr_type(
                vec![(value_name.clone(), VariableType::IllegalRecursion)],
                def_expr,
            )?;
            let inferred_global_type_decl = ctx.generalize_type_instance(inferred_type);
            Ok(inferred_global_type_decl)
        }
        (None, true) => {
            let inference_variable_type_instance = ctx.create_inference_variable_type_instance();
            ctx.with_vars_check_expr_type(
                vec![(
                    value_name.clone(),
                    VariableType::Instance(inference_variable_type_instance.clone()),
                )],
                inference_variable_type_instance.clone(),
                def_expr,
            )?;
            let inference_variable_have_type_instance =
                ctx.convert_to_have_type_instance(inference_variable_type_instance);
            let inferred_global_type_decl =
                ctx.generalize_type_instance(inference_variable_have_type_instance);
            Ok(inferred_global_type_decl)
        }
    }
}

/* When we are reasoning about types, we use type expressions extended
with inference variables and skolem constants. Inference variables
represent types to be solved for. Skolem constants represent specific
but unknown types. These have no (free) type variables. */

use type_logic::{HaveTypeInstance, TypeDecl, TypeInstance, UnresolvedInference, WantTypeInstance};

/* Most of our checking handles both a check path and an inference path. They
use much the same logic but the inference path potentially exploits the fact
that we have no type to check against. */

enum CheckType {
    Infer(UnresolvedInference),
    Check(WantTypeInstance),
}

impl CheckType {
    fn infer(unresolved_inference: UnresolvedInference) -> Self {
        CheckType::Infer(unresolved_inference)
    }
}

/* Convert a check type into a type instance for use elsewhere — e.g.,
combining with a type inference variable instance to create a function.
This consumes the unresolved instance in the inference case, so it
always consumes the CheckType value including in the checking case
where we are working with a WantTypeInstance. */

impl CheckType {
    fn eval_with_type_instance<F>(self, inner: F) -> Result<(), Error>
    where
        F: FnOnce(TypeInstance) -> Result<(), Error>,
    {
        match self {
            CheckType::Infer(unresolved_inference) => {
                inner(unresolved_inference.convert_to_inference_variable_type_instance())
            }
            CheckType::Check(want_type_instance) => {
                inner(want_type_instance.convert_to_type_instance())
            }
        }
    }
}

/* Local variable types can be declared in a variety of ways depending on
whether we  are inferring them, have already resolved a type, or they are
signaling an illegal recursion. */

#[derive(Clone)]
enum VariableType {
    Instance(TypeInstance),
    Declaration(TypeDecl),
    IllegalRecursion,
}

/* When we track variable bindings, we map names to variable types. */

type VariableBinding = (ValueName, VariableType);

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

struct Context<'a, ENV: EnvLookup> {
    type_logic_context: std::cell::UnsafeCell<type_logic::Context>,
    vars: Vec<VariableBinding>,
    global_env: &'a ENV,
}

impl<'a, ENV: EnvLookup> Context<'a, ENV> {
    fn new(global_env: &'a ENV) -> Self {
        Self {
            type_logic_context: type_logic::Context::new().into(),
            vars: Vec::with_capacity(16),
            global_env,
        }
    }

    /* We now have the pieces we need in order to handle variable instantiation. */

    fn instantiate_var(&mut self, var_name: &ValueName) -> Result<HaveTypeInstance, Error> {
        // Ugh: We use cloned below to get the borrow checker to stop thinking
        // that self is in use. If we just leave opt_var_type as a reference,
        // then it could be a reference inside self which means that it is
        // unsafe to then do a mutable borrow on self in the local declaration
        // case.
        let opt_var_type = self
            .vars
            .iter()
            .rev()
            .find(|(lname, _)| lname == var_name)
            .map(|(_, lv_type)| lv_type)
            .cloned();
        match opt_var_type {
            None => match self.global_env.lookup_global_value(var_name) {
                Some(global_type_decl) => Ok(self.instantiate_global_type_decl(&global_type_decl)),
                None => Err(Error::Ext(ErrorExt::VariableNotFound(var_name.clone()))),
            },
            Some(VariableType::Instance(instance)) => Ok(self.convert_to_have_type_instance(instance)),
            Some(VariableType::Declaration(type_decl)) => {
                Ok(self.instantiate_type_decl(&type_decl))
            }
            Some(VariableType::IllegalRecursion) => {
                Err(Error::Ext(ErrorExt::IllegalRecursion(var_name.clone())))
            }
        }
    }

    fn infer_expr_type(&mut self, expr: &Expr) -> Result<HaveTypeInstance, Error> {
        self.with_unresolved_inference(|inner_ctx, unresolved_inference| {
            inner_ctx.check_expr(CheckType::infer(unresolved_inference), expr)
        })
    }

    fn check_expr_type(
        &mut self,
        expr_type_instance: TypeInstance,
        expr: &Expr,
    ) -> Result<(), Error> {
        self.with_want_type_instance(expr_type_instance, |inner_ctx, want_type_instance| {
            inner_ctx.check_expr_want_type(want_type_instance, expr)
        })
    }

    fn check_expr_want_type(
        &mut self,
        expr_want_type_instance: WantTypeInstance,
        expr: &Expr,
    ) -> Result<(), Error> {
        self.check_expr(CheckType::Check(expr_want_type_instance), expr)
    }

    fn check_expr_type_decl(&mut self, type_decl: TypeDecl, def_expr: &Expr) -> Result<(), Error> {
        self.with_type_decl_as_want_type_instance(&type_decl, |inner_ctx2, want_type_instance| {
            inner_ctx2.check_expr_want_type(want_type_instance, def_expr)
        })
    }

    fn check_bool(&mut self, expr: &Expr) -> Result<(), Error> {
        let bool_type_instance = self.bool_type_instance();
        self.check_expr_type(bool_type_instance, expr)
    }

    fn check_have_type(
        &mut self,
        check_type: CheckType,
        have_type_instance: HaveTypeInstance,
    ) -> Result<(), Error> {
        match check_type {
            CheckType::Infer(unresolved_inference) => {
                self.resolve_inference_variable(unresolved_inference, have_type_instance)
            }
            CheckType::Check(want_type_instance) => {
                self.check_want_have(want_type_instance, have_type_instance)
            }
        }
    }

    fn check_expr(&mut self, check_type: CheckType, expr: &Expr) -> Result<(), Error> {
        use Expr as E;
        match expr {
            E::Var(var_name) => {
                let instantiated = self.instantiate_var(var_name)?;
                self.check_have_type(check_type, instantiated)
            }
            E::Const(type_name) => {
                let instantiated = self.instantiate_const(type_name);
                self.check_have_type(check_type, instantiated)
            }
            E::Unit => {
                let unit_type_instance = self.unit_type_instance();
                let unit_have_type_instance =
                    self.convert_to_have_type_instance(unit_type_instance);
                self.check_have_type(check_type, unit_have_type_instance)
            }
            E::Tuple(element_exprs) => match check_type {
                CheckType::Infer(unresolved_inference) => {
                    self.infer_tuple(unresolved_inference, element_exprs)
                }
                CheckType::Check(want_type_instance) => {
                    self.check_tuple(want_type_instance, element_exprs)
                }
            },
            E::IfThenElse(if_expr) => {
                self.check_bool(&if_expr.cond_expr)?;
                check_type.eval_with_type_instance(|check_type_instance| {
                    self.check_expr_type(check_type_instance.clone(), &if_expr.consequent_expr)?;
                    self.check_expr_type(check_type_instance, &if_expr.alternative_expr)
                })
            }
            E::Apply(apply_expr) => check_type.eval_with_type_instance(|result_type_instance| {
                let param_type_instance = self.create_inference_variable_type_instance();
                let fn_type_instance =
                    TypeInstance::func(param_type_instance.clone(), result_type_instance);
                self.check_expr_type(fn_type_instance, &apply_expr.fn_expr)?;
                self.check_expr_type(param_type_instance, &apply_expr.arg_expr)
            }),
            E::Lambda(lambda_expr) => match check_type {
                CheckType::Infer(unresolved_inference) => self.infer_lambda(
                    unresolved_inference,
                    &lambda_expr.param_pat,
                    &lambda_expr.body_expr,
                ),
                CheckType::Check(want_type_instance) => self.check_lambda(
                    want_type_instance,
                    &lambda_expr.param_pat,
                    &lambda_expr.body_expr,
                ),
            },
            E::LetPat(let_pat_expr) => match &let_pat_expr.pattern {
                Pattern::Unit => Err(Error::Ext(ErrorExt::LetUnitIsNonSensical)),
                Pattern::Var(var_name) => self.check_let_single_value(
                    check_type,
                    Some(var_name.clone()),
                    &let_pat_expr.opt_type_decl,
                    &let_pat_expr.def_expr,
                    &let_pat_expr.body_expr,
                ),
                Pattern::Blank(_) => self.check_let_single_value(
                    check_type,
                    None,
                    &let_pat_expr.opt_type_decl,
                    &let_pat_expr.def_expr,
                    &let_pat_expr.body_expr,
                ),
                pattern => self.check_let_pattern(
                    check_type,
                    pattern,
                    &let_pat_expr.opt_type_decl,
                    &let_pat_expr.def_expr,
                    &let_pat_expr.body_expr,
                ),
            },
        }
    }

    fn infer_tuple(
        &mut self,
        unresolved_inference: UnresolvedInference,
        element_exprs: &[Expr],
    ) -> Result<(), Error> {
        let inferred_element_have_type_instances = element_exprs
            .iter()
            .map(|element_expr| self.infer_expr_type(element_expr))
            .collect::<Result<Vec<HaveTypeInstance>, Error>>()?;
        let tuple_have_type_instance =
            HaveTypeInstance::tuple(&inferred_element_have_type_instances);
        self.resolve_inference_variable(unresolved_inference, tuple_have_type_instance)
    }

    fn check_tuple(
        &mut self,
        want_type_instance: WantTypeInstance,
        element_exprs: &[Expr],
    ) -> Result<(), Error> {
        self.with_split_want_tuple(
            element_exprs.len(),
            want_type_instance,
            |inner_ctx, element_type_instances| {
                // Check each element. split_tuple should have ensured that the counts match.
                assert!(element_exprs.len() == element_type_instances.len());
                for (expr, expr_type_instance) in element_exprs.iter().zip(element_type_instances) {
                    // We need to clone because we may not own the slice inside element_type_instances.
                    inner_ctx.check_expr_type(expr_type_instance, expr)?;
                }
                // If successful, report it
                Ok(())
            },
        )
    }

    fn infer_lambda(
        &mut self,
        unresolved_inference: UnresolvedInference,
        param_pat: &Pattern,
        body_expr: &Expr,
    ) -> Result<(), Error> {
        let (param_pat_type_instance, param_var_bindings) =
            self.infer_pattern_type_instance_and_variable_bindings(param_pat)?;
        // We create the param and result types and then use inference to fill them in.
        let result_have_type_instance =
            self.with_vars_infer_expr_type(param_var_bindings, body_expr)?;
        let func_have_type_instance =
            HaveTypeInstance::func(param_pat_type_instance, result_have_type_instance);
        self.resolve_inference_variable(unresolved_inference, func_have_type_instance)
    }

    fn check_lambda(
        &mut self,
        want_type_instance: WantTypeInstance,
        param_pat: &Pattern,
        body_expr: &Expr,
    ) -> Result<(), Error> {
        // We split the want type as a function and then check its logic.
        self.with_split_want_function_over_param_pattern(
            want_type_instance, param_pat,
            |inner_ctx, param_var_bindings, result_want_type_instance| {
                inner_ctx.with_vars_check_expr_want_type(
                    param_var_bindings,
                    result_want_type_instance,
                    body_expr,
                )
            },
        )
    }

    fn check_let_single_value(
        &mut self,
        check_type: CheckType,
        opt_var_name: Option<ValueName>,
        opt_global_type_decl: &Option<GlobalTypeDecl>,
        def_expr: &Expr,
        body_expr: &Expr,
    ) -> Result<(), Error> {
        match opt_global_type_decl {
            Some(global_type_decl) => {
                let lexical_type_decl =
                    self.import_global_type_decl_as_lexical_type_decl(global_type_decl);
                let body_var_types = opt_var_name_and_variable_type_to_var_types(
                    &opt_var_name,
                    VariableType::Declaration(lexical_type_decl.clone()),
                );
                let def_var_types = if allow_recursion(def_expr) {
                    body_var_types.clone()
                } else {
                    disallow_recursion(&body_var_types)
                };
                // Check body before definition because we have a global type.
                self.with_vars_check_expr(body_var_types, check_type, body_expr)?;
                self.with_vars_check_expr_type_decl(def_var_types, lexical_type_decl, def_expr)
            }
            None => {
                let body_var_types = if allow_recursion(def_expr) {
                    let inference_type = self.create_inference_variable_type_instance();
                    let var_types = opt_var_name_and_variable_type_to_var_types(
                        &opt_var_name,
                        VariableType::Instance(inference_type.clone()),
                    );
                    self.with_vars_check_expr_type(var_types.clone(), inference_type, def_expr)?;
                    var_types
                } else {
                    let def_var_types = opt_var_name_and_variable_type_to_var_types(
                        &opt_var_name,
                        VariableType::IllegalRecursion,
                    );
                    let inferred_type = self.with_vars_infer_expr_type(def_var_types, def_expr)?;
                    opt_var_name_and_variable_type_to_var_types(
                        &opt_var_name,
                        VariableType::Instance(inferred_type.convert_to_type_instance()),
                    )
                };
                self.with_vars_check_expr(body_var_types, check_type, body_expr)
            }
        }
    }

    /* The let tuple case is pretty much the same as let_var except that we never infer but always check.  */

    fn check_let_pattern(
        &mut self,
        check_type: CheckType,
        pattern: &Pattern,
        opt_global_type_decl: &Option<GlobalTypeDecl>,
        def_expr: &Expr,
        body_expr: &Expr,
    ) -> Result<(), Error> {
        // We could check here for failure to define any names because that's not an interesting
        // case, but it is not the job of the type checker to keep us from writing useless code.
        // It just needs to keep us from writing incorrect code.

        match opt_global_type_decl {
            Some(global_type_decl) => {
                let lexical_type_decl =
                    self.import_global_type_decl_as_lexical_type_decl(global_type_decl);
                let body_var_types =
                    self.split_type_decl_over_pattern(&lexical_type_decl, pattern)?;
                let def_var_types = if allow_recursion(def_expr) {
                    body_var_types.clone()
                } else {
                    disallow_recursion(&body_var_types)
                };
                /* When we have a declaration, we check the body first because this helps propagate information
                back to the definition. */
                self.with_vars_check_expr(body_var_types, check_type, body_expr)?;
                self.with_vars_check_expr_type_decl(def_var_types, lexical_type_decl, def_expr)
            }
            None => {
                let (def_type, body_var_types) =
                    self.infer_pattern_type_instance_and_variable_bindings(pattern)?;
                let def_var_types = if allow_recursion(def_expr) {
                    body_var_types.clone()
                } else {
                    disallow_recursion(&body_var_types)
                };
                /* Check the definition before the body so that we prefer left-to-right. */
                self.with_vars_check_expr_type(def_var_types, def_type, def_expr)?;
                self.with_vars_check_expr(body_var_types, check_type, body_expr)
            }
        }
    }

    fn with_vars_check_expr(
        &mut self,
        var_types: Vec<VariableBinding>,
        check_type: CheckType,
        expr: &Expr,
    ) -> Result<(), Error> {
        self.with_vars(var_types, |inner_ctx| {
            inner_ctx.check_expr(check_type, expr)
        })
    }

    fn with_vars_check_expr_type(
        &mut self,
        var_types: Vec<VariableBinding>,
        expr_type_instance: TypeInstance,
        expr: &Expr,
    ) -> Result<(), Error> {
        self.with_vars(var_types, |inner_ctx| {
            inner_ctx.check_expr_type(expr_type_instance, expr)
        })
    }

    fn with_vars_check_expr_want_type(
        &mut self,
        var_types: Vec<VariableBinding>,
        expr_want_type_instance: WantTypeInstance,
        expr: &Expr,
    ) -> Result<(), Error> {
        self.with_vars(var_types, |inner_ctx| {
            inner_ctx.check_expr_want_type(expr_want_type_instance, expr)
        })
    }

    fn with_vars_check_expr_type_decl(
        &mut self,
        var_types: Vec<VariableBinding>,
        type_decl: TypeDecl,
        expr: &Expr,
    ) -> Result<(), Error> {
        self.with_vars(var_types, |inner_ctx| {
            inner_ctx.check_expr_type_decl(type_decl, expr)
        })
    }

    fn with_vars_infer_expr_type(
        &mut self,
        var_types: Vec<VariableBinding>,
        expr: &Expr,
    ) -> Result<HaveTypeInstance, Error> {
        self.with_vars(var_types, |inner_ctx| inner_ctx.infer_expr_type(expr))
    }

    /* with_vars is similar to with_pattern_element in that it makes variable names
    optional and will simply not push absent names onto the active variables
    stack. */

    fn with_vars<F, X>(&mut self, var_types: Vec<VariableBinding>, inner: F) -> Result<X, Error>
    where
        F: FnOnce(&mut Self) -> Result<X, Error>,
    {
        let old_height = self.vars.len();

        for (var_name, var_type) in var_types {
            self.vars.push((var_name, var_type));
        }

        let rx = inner(self);

        self.vars.truncate(old_height);

        rx
    }
}

/* Functions that do not require the context */

/* Do we want to allow recursive definitions for this variant on
definition expressions. In the simple case, we allow this for lambda
expressions. */

fn allow_recursion(expr: &Expr) -> bool {
    match expr {
        Expr::Lambda(..) => true,
        Expr::Unit => true,
        Expr::Const(..) => true,
        Expr::Tuple(elements) => elements.iter().all(allow_recursion),
        _ => false,
    }
}

fn disallow_recursion<V: Clone>(
    body_pattern_elements_and_types: &[(V, VariableType)],
) -> Vec<(V, VariableType)> {
    body_pattern_elements_and_types
        .iter()
        .map(|(v, _)| (v.clone(), VariableType::IllegalRecursion))
        .collect::<Vec<_>>()
}

fn opt_var_name_and_variable_type_to_var_types(
    opt_var_name: &Option<ValueName>,
    var_type: VariableType,
) -> Vec<VariableBinding> {
    match opt_var_name {
        Some(var_name) => vec![(var_name.clone(), var_type)],
        None => vec![],
    }
}

/* Type Logic Context bridge code. See notes above about the use of UnsafeCell to allow re-entrant logic. */

/* Type instance creation */

impl<'a, ENV: EnvLookup> Context<'a, ENV> {
    fn create_inference_variable_type_instance(&mut self) -> TypeInstance {
        self.type_logic_context
            .get_mut()
            .create_inference_variable_type_instance()
    }

    fn convert_to_have_type_instance(&mut self, type_instance: TypeInstance) -> HaveTypeInstance {
        self.type_logic_context
            .get_mut()
            .convert_to_have_type_instance(type_instance)
    }

    fn with_want_type_instance<F>(
        &mut self,
        type_instance: TypeInstance,
        inner: F,
    ) -> Result<(), Error>
    where
        F: FnOnce(&mut Self, WantTypeInstance) -> Result<(), Error>,
    {
        let type_logic_context = unsafe { &mut *self.type_logic_context.get() };
        type_logic_context.with_want_type_instance(type_instance, |_, want_type_instance| {
            inner(self, want_type_instance)
        })
    }

    fn with_unresolved_inference<F>(&mut self, inner: F) -> Result<HaveTypeInstance, Error>
    where
        F: FnOnce(&mut Self, UnresolvedInference) -> Result<(), Error>,
    {
        // See notes above about our use of unsafe when using scoped operations for the
        // type logic context.
        let type_logic_context = unsafe { &mut *self.type_logic_context.get() };
        type_logic_context
            .with_unresolved_inference(|_, unresolved_inference| inner(self, unresolved_inference))
    }

    /* Resolve an unresolved inference variable thereby eating the unresolved inference. */

    fn resolve_inference_variable(
        &mut self,
        unresolved_inference: UnresolvedInference,
        resolution: HaveTypeInstance,
    ) -> Result<(), Error> {
        self.type_logic_context
            .get_mut()
            .resolve_unresolved_inference(unresolved_inference, resolution)
    }

    /* Take a local type decl and convert it int a type instance by skolemizing the
    type variables referenced in the type decl and pushing them onto the type variable
    stack. The stack will be cleaned up when we exit. Because the inner function returns
    () if it succeeds, we cannot have any skolem leakage through this function. */

    fn with_type_decl_as_want_type_instance<F>(
        &mut self,
        type_decl: &TypeDecl,
        inner: F,
    ) -> Result<(), Error>
    where
        F: FnOnce(&mut Self, WantTypeInstance) -> Result<(), Error>,
    {
        let type_logic_context = unsafe { &mut *self.type_logic_context.get() };
        type_logic_context.with_type_decl_as_want_type_instance(
            type_decl,
            |_, variable_replacements, want_type_instance| {
                self.with_active_type_vars(variable_replacements, |inner_ctx| {
                    inner(inner_ctx, want_type_instance)
                })
            },
        )
    }

    /* Push type variables. */

    fn with_active_type_vars<R, F>(
        &mut self,
        new_active_type_vars: Vec<type_logic::ActiveTypeVarEntry>,
        inner: F,
    ) -> R
    where
        F: FnOnce(&mut Self) -> R,
    {
        let type_logic_context = unsafe { &mut *self.type_logic_context.get() };
        type_logic_context.with_active_type_vars(new_active_type_vars, |_| inner(self))
    }

    /* Split a want type instance into a paramter and a result want type instance.
    Further split the parameter type instance into a set of variable bindings. */

    fn with_split_want_function_over_param_pattern<F>( &mut self, fn_want_type_instance: WantTypeInstance, param_pat: &Pattern,
            inner: F ) -> Result<(), Error>
    where F: FnOnce(&mut Self, Vec<VariableBinding>, WantTypeInstance) -> Result<(), Error>
    {
        let type_logic_context = unsafe { &mut *self.type_logic_context.get() };
        type_logic_context.with_split_want_function(
            fn_want_type_instance,
            |_, param_type_instance, result_want_type_instance| {
                let (param_pat_type_instance, param_var_bindings) =
                    self.infer_pattern_type_instance_and_variable_bindings(param_pat)?;
                self.with_want_type_instance(
                    param_pat_type_instance,
                    |inner_ctx2, want_param_pat_type_instance| {
                        let param_have_type_instance =
                            inner_ctx2.convert_to_have_type_instance(param_type_instance);
                        inner_ctx2.check_want_have(
                            want_param_pat_type_instance,
                            param_have_type_instance,
                        )
                    },
                )?;
                // let param_var_bindings = param_bindings.into_iter().map(|(param_name, param_type_instance)| (param_name, VariableType::Instance(param_type_instance))).collect::<Vec<_>>();
                inner(self, param_var_bindings, result_want_type_instance)
            },
        )
    }

    /* Split a type instance expression into a parameter and a result type instance.
    If the input type instance is not a function or an unresolved inference variable,
    then we generate an error. */
    fn with_split_want_function<F>(
        &mut self,
        fn_want_type_instance: WantTypeInstance,
        inner: F,
    ) -> Result<(), Error>
    where
        F: FnOnce(&mut Self, TypeInstance, WantTypeInstance) -> Result<(), Error>,
    {
        let type_logic_context = unsafe { &mut *self.type_logic_context.get() };
        type_logic_context.with_split_want_function(
            fn_want_type_instance,
            |_, param_type_instance, result_want_type_instance| {
                inner(self, param_type_instance, result_want_type_instance)
            },
        )
    }

    fn with_split_want_tuple<F>(
        &mut self,
        tuple_size: usize,
        tuple_want_type_instance: WantTypeInstance,
        inner: F,
    ) -> Result<(), Error>
    where
        F: FnOnce(&mut Self, Vec<TypeInstance>) -> Result<(), Error>,
    {
        let type_logic_context = unsafe { &mut *self.type_logic_context.get() };
        type_logic_context.with_split_want_tuple(
            tuple_size,
            tuple_want_type_instance,
            |_, elements| inner(self, elements),
        )
    }

    /* Pattern support */

    fn split_type_decl_over_pattern(
        &mut self,
        type_decl: &TypeDecl,
        pattern: &Pattern,
    ) -> Result<Vec<VariableBinding>, Error> {
        let variable_decls = self
            .type_logic_context
            .get_mut()
            .split_type_decl_over_pattern(type_decl, pattern)?;
        let variable_bindings = variable_decls
            .into_iter()
            .map(|(var_name, var_decl)| (var_name, VariableType::Declaration(var_decl)))
            .collect::<Vec<_>>();
        Ok(variable_bindings)
    }

    fn infer_pattern_type_instance_and_variable_bindings(
        &mut self,
        pattern: &Pattern,
    ) -> Result<(TypeInstance, Vec<VariableBinding>), Error> {
        let (type_instance, variable_instances) = self
            .type_logic_context
            .get_mut()
            .infer_pattern_type_instance_and_bindings(pattern)?;
        let variable_bindings = variable_instances
            .into_iter()
            .map(|(var_name, var_instance)| (var_name, VariableType::Instance(var_instance)))
            .collect::<Vec<_>>();
        Ok((type_instance, variable_bindings))
    }

    /* We can convert a lexical GlobalTypeDecl into a TypeDecl replacing any type
    variables already in scope with their current binding. */

    fn import_global_type_decl_as_lexical_type_decl(
        &mut self,
        global_type_decl: &GlobalTypeDecl,
    ) -> TypeDecl {
        self.type_logic_context
            .get_mut()
            .import_global_type_decl_as_lexical_type_decl(global_type_decl)
    }

    /* Convert the free type variables in a declaration to type inference variables. */

    fn instantiate_type_decl(&mut self, type_decl: &TypeDecl) -> HaveTypeInstance {
        self.type_logic_context
            .get_mut()
            .instantiate_type_decl(type_decl)
    }

    fn instantiate_const(&mut self, type_name: &TypeName) -> HaveTypeInstance {
        let instantiated = self
            .type_logic_context
            .get_mut()
            .instantiate_const(type_name);
        self.convert_to_have_type_instance(instantiated)
    }

    fn bool_type_instance(&mut self) -> TypeInstance {
        self.type_logic_context.get_mut().bool_type_instance()
    }

    fn unit_type_instance(&mut self) -> TypeInstance {
        self.type_logic_context.get_mut().unit_type_instance()
    }

    pub fn check_want_have(
        &mut self,
        want_type_instance: WantTypeInstance,
        have_type_instance: HaveTypeInstance,
    ) -> Result<(), Error> {
        self.type_logic_context
            .get_mut()
            .check_want_have(want_type_instance, have_type_instance)
    }

    /* Instantiate a global type decl independent of the type variable stack. */

    fn instantiate_global_type_decl(&mut self, global_type_decl: &GlobalTypeDecl) -> HaveTypeInstance {
        self.type_logic_context
            .get_mut()
            .instantiate_global_type_decl(global_type_decl)
    }

    /* Convert back from a type instance to a global type declaration */

    fn generalize_type_instance(&mut self, have_type_instance: HaveTypeInstance) -> GlobalTypeDecl {
        self.type_logic_context
            .get_mut()
            .generalize_type_instance(have_type_instance)
    }
}
