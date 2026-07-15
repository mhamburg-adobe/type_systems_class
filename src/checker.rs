/* Type Checker */

use crate::expr;
use crate::global_type_decl::GlobalTypeDecl;
use crate::names::{TypeName, ValueName};
use crate::pattern;
use crate::type_logic;
use crate::utils;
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
}

impl std::fmt::Display for ErrorExt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> Result<(), std::fmt::Error> {
        match self {
            ErrorExt::IllegalRecursion(value_name) => {
                write!(f, "Illegal recursive definition for {}", value_name)
            }
            ErrorExt::VariableNotFound(var_name) => {
                write!(f, "No definition was found for {}", var_name)
            }
        }
    }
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

    match opt_global_type_decl {
        Some(global_type_decl) => {
            let local_type_decl =
                ctx.import_global_type_decl_as_lexical_type_decl(global_type_decl);
            ctx.check_possibly_recursive_var_definition(
                value_name.clone(),
                local_type_decl,
                def_expr,
            )?;
            Ok(global_type_decl.clone())
        }
        None => {
            let inferred_have_type_instance =
                ctx.infer_possibly_recursive_var_definition(value_name.clone(), def_expr)?;
            Ok(ctx.generalize_type_instance(inferred_have_type_instance))
        }
    }
}

/* When we are reasoning about types, we use type expressions extended
with inference variables and skolem constants. Inference variables
represent types to be solved for. Skolem constants represent specific
but unknown types. These have no (free) type variables. */

use type_logic::{HaveTypeInstance, TypeDecl, UnresolvedInference, WantTypeInstance};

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

/* We could just provide a mechanism, here and in WantTypeInstance, to allow duplication of the
type, but using this with a callback keeps the information flowing downward through the call
tree rather than floating off into a less certain environment. */

impl CheckType {
    fn with_fork<F>(self, inner: F) -> Result<(), Error>
    where
        F: FnOnce(Self, Self) -> Result<(), Error>,
    {
        self.with_want_type_instance(|want_type_instance| {
            want_type_instance.with_fork(|want_1, want_2| {
                inner(CheckType::Check(want_1), CheckType::Check(want_2))
            })
        })
    }
}

/* We can also convert to a want type instance.  */

impl CheckType {
    fn with_want_type_instance<F>(self, inner: F) -> Result<(), Error>
    where
        F: FnOnce(WantTypeInstance) -> Result<(), Error>,
    {
        let want_type = match self {
            CheckType::Infer(unresolved_inference) => {
                WantTypeInstance::new_from_unresolved_inference(unresolved_inference)
            }
            CheckType::Check(want_type_instance) => want_type_instance,
        };
        inner(want_type)
    }
}

/* Local variable types can be declared in a variety of ways depending on
whether we  are inferring them, have already resolved a type, or they are
signaling an illegal recursion. */

#[derive(Clone)]
enum VariableType {
    HaveInstance(HaveTypeInstance),
    Declaration(TypeDecl),
    PatternProjection(Pattern, ValueName, Box<VariableType>),
    IllegalRecursion,
}

impl VariableType {
    fn new_from_have_type_instance(have_type_instance: HaveTypeInstance) -> Self {
        Self::HaveInstance(have_type_instance)
    }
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

    fn instantiate_named_value(&mut self, var_name: &ValueName) -> Result<HaveTypeInstance, Error> {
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
            Some(var_type) => self.instantiate_var_type(var_name, &var_type),
            None => match self.global_env.lookup_global_value(var_name) {
                Some(global_type_decl) => {
                    Ok(self.instantiate_global_type_decl_unscoped(&global_type_decl))
                }
                None => Err(Error::Ext(ErrorExt::VariableNotFound(var_name.clone()))),
            },
        }
    }

    fn instantiate_var_type(
        &mut self,
        var_name: &ValueName,
        var_type: &VariableType,
    ) -> Result<HaveTypeInstance, Error> {
        match var_type {
            VariableType::HaveInstance(have_type_instance) => Ok(have_type_instance.clone()),
            VariableType::Declaration(type_decl) => {
                Ok(self.instantiate_type_decl_unscoped(type_decl))
            }
            VariableType::IllegalRecursion => {
                Err(Error::Ext(ErrorExt::IllegalRecursion(var_name.clone())))
            }
            VariableType::PatternProjection(pattern, element_name, base_type_decl) => {
                // The base type according to the type declaration
                let base_have_type_instance =
                    self.instantiate_var_type(element_name, base_type_decl)?;
                self.project_have_type_instance_through_pattern(
                    base_have_type_instance,
                    pattern,
                    element_name,
                )
            }
        }
    }

    fn check_possibly_recursive_var_definition(
        &mut self,
        var_name: ValueName,
        type_decl: TypeDecl,
        def_expr: &Expr,
    ) -> Result<(), Error> {
        let var_type = if allow_recursion(def_expr) {
            VariableType::Declaration(type_decl.clone())
        } else {
            VariableType::IllegalRecursion
        };
        self.with_vars_check_expr_type_decl(vec![(var_name, var_type)], type_decl, def_expr)
    }

    fn infer_possibly_recursive_var_definition(
        &mut self,
        var_name: ValueName,
        def_expr: &Expr,
    ) -> Result<HaveTypeInstance, Error> {
        if allow_recursion(def_expr) {
            /* When recursive, we need to create a type inference variable to close the loop and then check
            against it. */
            let (want_type_instance, have_type_instance) =
                self.create_inference_variable_want_have_type_instances_at_current_scope_depth();
            self.with_vars_check_expr_want_type(
                vec![(
                    var_name,
                    VariableType::new_from_have_type_instance(have_type_instance.clone()),
                )],
                want_type_instance,
                def_expr,
            )?;
            Ok(have_type_instance)
        } else {
            self.with_vars_infer_expr_type(
                vec![(var_name, VariableType::IllegalRecursion)],
                def_expr,
            )
        }
    }

    fn infer_expr_type(&mut self, expr: &Expr) -> Result<HaveTypeInstance, Error> {
        self.with_unresolved_inference_at_current_scope_depth(|inner_self, unresolved_inference| {
            inner_self.check_expr(CheckType::infer(unresolved_inference), expr)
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
        self.with_type_decl_as_want_type_instance(&type_decl, |inner_self, want_type_instance| {
            inner_self.check_expr_want_type(want_type_instance, def_expr)
        })
    }

    fn check_bool(&mut self, expr: &Expr) -> Result<(), Error> {
        let bool_want_type_instance = self.bool_want_type_instance();
        self.check_expr_want_type(bool_want_type_instance, expr)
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
                let instantiated = self.instantiate_named_value(var_name)?;
                self.check_have_type(check_type, instantiated)
            }
            E::Const(type_name) => {
                let instantiated = self.instantiate_const(type_name);
                self.check_have_type(check_type, instantiated)
            }
            E::Unit => {
                let unit_have_type_instance = self.unit_have_type_instance();
                self.check_have_type(check_type, unit_have_type_instance)
            }
            E::Tuple(element_exprs) => match check_type {
                CheckType::Infer(unresolved_inference) => {
                    let inferred_element_have_type_instances = element_exprs
                        .iter()
                        .map(|element_expr| self.infer_expr_type(element_expr))
                        .collect::<Result<Vec<HaveTypeInstance>, Error>>()?;
                    let tuple_have_type_instance =
                        HaveTypeInstance::tuple(inferred_element_have_type_instances);
                    self.resolve_inference_variable(unresolved_inference, tuple_have_type_instance)
                }
                CheckType::Check(want_type_instance) => {
                    self.with_split_tuple_want_type_instance(
                        element_exprs.len(),
                        want_type_instance,
                        |inner_self, split_want_type_instances| {
                            // Check each element. split_tuple should have ensured that the counts match.
                            assert!(element_exprs.len() == split_want_type_instances.len());
                            split_want_type_instances
                                .into_iter()
                                .zip(element_exprs)
                                .try_for_each(|(want_type_instance, expr)| {
                                    inner_self.check_expr_want_type(want_type_instance, expr)
                                })
                        },
                    )
                }
            },
            E::IfThenElse(if_expr) => {
                self.check_bool(&if_expr.cond_expr)?;
                check_type.with_fork(|check_type_1, check_type_2| {
                    self.check_expr(check_type_1, &if_expr.consequent_expr)?;
                    self.check_expr(check_type_2, &if_expr.alternative_expr)
                })
            }
            E::Apply(apply_expr) => match check_type {
                CheckType::Infer(_) => {
                    let fn_have_type_instance = self.infer_expr_type(&apply_expr.fn_expr)?;
                    let (fn_param_want_type_instance, fn_result_have_type_instance) =
                        self.split_function_have_type_instance(fn_have_type_instance)?;
                    self.check_expr_want_type(fn_param_want_type_instance, &apply_expr.arg_expr)?;
                    self.check_have_type(check_type, fn_result_have_type_instance)
                }
                CheckType::Check(result_want_type_instance) => {
                    // Create inference variable at current scope because we will be using it here and
                    // hence it is a point we could escape to.
                    let (want_param_type_instance, have_param_type_instance) = self
                        .create_inference_variable_want_have_type_instances_at_current_scope_depth(
                        );
                    let fn_want_type_instance =
                        WantTypeInstance::func(have_param_type_instance, result_want_type_instance);
                    self.check_expr_want_type(fn_want_type_instance, &apply_expr.fn_expr)?;
                    self.check_expr_want_type(want_param_type_instance, &apply_expr.arg_expr)
                }
            },
            E::Lambda(lambda_expr) => match check_type {
                CheckType::Infer(unresolved_inference) => {
                    let (param_pat_want_type_instance, param_pat_var_bindings) = self
                        .construct_pattern_want_type_instance_and_variable_bindings_at_current_scope(
                            &lambda_expr.param_pat,
                        )?;
                    // We create the param and result types and then use inference to fill them in.
                    let result_have_type_instance = self.with_vars_infer_expr_type(
                        param_pat_var_bindings,
                        &lambda_expr.body_expr,
                    )?;
                    let func_have_type_instance = HaveTypeInstance::func(
                        param_pat_want_type_instance,
                        result_have_type_instance,
                    );
                    self.resolve_inference_variable(unresolved_inference, func_have_type_instance)
                }
                CheckType::Check(want_type_instance) => {
                    // We split the want type as a function and then check its logic.
                    self.with_split_function_want_type_instance(want_type_instance,
                    |inner_self, param_have_type_instance, result_want_type_instance| {
                        let ( param_pat_want_type_instance, param_pat_have_types ) =
                            /* Check the parameter type against the pattern type.  */
                            inner_self.construct_pattern_want_type_instance_and_variable_have_types_at_current_scope_depth(&lambda_expr.param_pat)?;
                            inner_self.check_want_have(param_pat_want_type_instance,param_have_type_instance.clone())?;
                            /* But we then build the variables as projections on the parameter type. */
                            let param_pat_var_bindings =
                                param_pat_have_types.into_iter()
                                .map(|(var_name, _)| ( var_name.clone(),
                                    VariableType::PatternProjection(lambda_expr.param_pat.clone(),
                                                var_name, VariableType::HaveInstance(param_have_type_instance.clone()).into())))
                                .collect::<Vec<_>>();
                            /* Now check the body of the functions. */
                            inner_self.with_vars_check_expr_want_type(
                                param_pat_var_bindings,
                                result_want_type_instance,
                                &lambda_expr.body_expr,
                            )
                    })
                }
            },
            E::LetPat(let_pat_expr) => {
                let body_var_bindings = self.check_let_pat_def(
                    &let_pat_expr.pattern,
                    &let_pat_expr.opt_type_decl,
                    &let_pat_expr.def_expr,
                )?;
                self.with_vars_check_expr(body_var_bindings, check_type, &let_pat_expr.body_expr)
            }
        }
    }

    /* Checking let expressions could be simple: infer or check the type of the definition and then
    make it available in the body. Checking the body is actually consistent. We need to get the
    right variable types to make available and then we check the expression against the supplied
    CheckType. There are options where we could do this before checking the definition and that
    might make more information available in the definition, but it also makes the progression
    through the code less consistent. So, we keep that final check of the body in place above
    and focus instead on the range of cases in checking the definition. For the case where
    we are defining a single variable, the logic is almost identical to the top level
    definition checks and it's just our result that differs. After that, we have
    two cases where we won't be defining any variables: the blank case and the unit
    case. The difference between these two is that the unit case needs to constrain
    the declared type if any to be unit as well and it always checks the definition
    against unit. The blank case, in contrast, can work with any type up to the limits
    of the type declaration. Without a type declaration, we just want to know that the
    definition compiles though in a pure language that wouldn't really matter since we
    will not need the value. With a type declaration, we want to know that it compiles
    to an expression producing a value that matches the type declaration but again
    that's just a check on code correctness since we do not actually produce the value.
    It's patterns where things get interesting since a pattern can either define
    the type or constrain a declared type and it can define zero or more final
    named values needing variable bindings in the definition for recursion and
    in the body for usage. */

    fn check_let_pat_def(
        &mut self,
        pattern: &Pattern,
        opt_global_type_decl: &Option<GlobalTypeDecl>,
        def_expr: &Expr,
    ) -> Result<Vec<VariableBinding>, Error> {
        let opt_lexical_type_decl = opt_global_type_decl.clone().map(|global_type_decl| {
            self.import_global_type_decl_as_lexical_type_decl(&global_type_decl)
        });

        match (opt_lexical_type_decl, pattern) {
            (None, Pattern::Var(var_name)) => {
                let inferred_have_type_instance =
                    self.infer_possibly_recursive_var_definition(var_name.clone(), def_expr)?;
                Ok(vec![(
                    var_name.clone(),
                    VariableType::new_from_have_type_instance(inferred_have_type_instance),
                )])
            }
            (None, Pattern::Blank(_)) => {
                // We need to check that the definition works but we don't
                // actually care about the type and there are no variables to
                // contend with.
                let _inferred_type = self.infer_expr_type(def_expr)?;
                Ok(vec![])
            }
            // Handle unit and general patterns
            (None, pattern) => {
                // Make sure that the definition expression satisfies unit, but we don't actually
                // care beyond that.
                let (pattern_want_type_instance, body_var_types) = self
                    .construct_pattern_want_type_instance_and_variable_bindings_at_current_scope(
                        pattern,
                    )?;
                let def_var_types = if allow_recursion(def_expr) {
                    body_var_types.clone()
                } else {
                    disallow_recursion(&body_var_types)
                };
                self.with_vars_check_expr_want_type(
                    def_var_types,
                    pattern_want_type_instance,
                    def_expr,
                )?;
                Ok(body_var_types)
            }
            // Handle the cases for which we have a type declaration
            (Some(type_decl), pattern) => {
                // Check that the declared type when instantiated would satisfy the pattern.
                // The variable bindings don't work here because we the type declaration means that
                // the let bound type may be polymorphic and hence we will need to rebind for
                // each usage.
                let (pattern_want_type_instance, pattern_have_types) = self
                    .construct_pattern_want_type_instance_and_variable_have_types_at_current_scope_depth(
                        pattern,
                    )?;
                let instantiated_type_decl = self.instantiate_type_decl_unscoped(&type_decl);
                self.check_want_have(pattern_want_type_instance, instantiated_type_decl)?;
                // We use pattern_have_types to build the variable bindings
                let body_var_types = pattern_have_types
                    .into_iter()
                    .map(|(pat_var_name, _)| {
                        (
                            pat_var_name.clone(),
                            VariableType::PatternProjection(
                                pattern.clone(),
                                pat_var_name,
                                VariableType::Declaration(type_decl.clone()).into(),
                            ),
                        )
                    })
                    .collect::<Vec<_>>();
                let def_var_types = if allow_recursion(def_expr) {
                    body_var_types.clone()
                } else {
                    disallow_recursion(&body_var_types)
                };
                self.with_vars_check_expr_type_decl(def_var_types, type_decl, def_expr)?;
                Ok(body_var_types)
            }
        }
    }

    /* Project a have type instance through a pattern. */

    fn project_have_type_instance_through_pattern(
        &mut self,
        have_type_instance: HaveTypeInstance,
        pattern: &Pattern,
        pattern_var_name: &ValueName,
    ) -> Result<HaveTypeInstance, Error> {
        // The types according to the pattern
        let (pattern_want_type_instance, var_have_types) = self
            .construct_pattern_want_type_instance_and_variable_have_types_at_current_scope_depth(
                pattern,
            )?;
        match var_have_types
            .into_iter()
            .find(|(bound_name, _)| bound_name == pattern_var_name)
        {
            None => Err(Error::Ext(ErrorExt::VariableNotFound(
                pattern_var_name.clone(),
            ))),
            Some((_, pattern_var_have_type_instance)) => {
                // Unify base_have_type_instance with the want type instance
                self.check_want_have(pattern_want_type_instance, have_type_instance)?;
                // And extract the have type instance from it
                Ok(pattern_var_have_type_instance)
            }
        }
    }

    /* Given a pattern but no specific wanted type, we infer the type we want for the pattern
    and the corresponding bindings. */

    fn construct_pattern_want_type_instance_and_variable_bindings_at_current_scope(
        &mut self,
        pattern: &Pattern,
    ) -> Result<(WantTypeInstance, Vec<VariableBinding>), Error> {
        let (pattern_want_type_instance, pattern_var_have_types) = self
            .construct_pattern_want_type_instance_and_variable_have_types_at_current_scope_depth(
                pattern,
            )?;
        let var_bindings = utils::map_second(
            pattern_var_have_types,
            VariableType::new_from_have_type_instance,
        );
        Ok((pattern_want_type_instance, var_bindings))
    }

    fn construct_pattern_want_type_instance_and_variable_have_types_at_current_scope_depth(
        &mut self,
        pattern: &Pattern,
    ) -> Result<(WantTypeInstance, Vec<(ValueName, HaveTypeInstance)>), Error> {
        let mut var_have_types = Vec::with_capacity(1);
        let want_type_instance = self
            .do_construct_pattern_want_type_instance_and_variable_have_types_at_current_scope_depth(
                &mut var_have_types,
                pattern,
            )?;
        Ok((want_type_instance, var_have_types))
    }

    fn do_construct_pattern_want_type_instance_and_variable_have_types_at_current_scope_depth(
        &mut self,
        var_have_types: &mut Vec<(ValueName, HaveTypeInstance)>,
        pattern: &Pattern,
    ) -> Result<WantTypeInstance, Error> {
        match pattern {
            Pattern::Unit => Ok(WantTypeInstance::unit()),
            Pattern::Blank(_) => {
                let (want_type_instance, _) = self
                    .create_inference_variable_want_have_type_instances_at_current_scope_depth();
                Ok(want_type_instance)
            }
            Pattern::Var(var_name) => {
                if var_have_types
                    .iter()
                    .any(|(bound_name, _)| bound_name == var_name)
                {
                    return Err(Error::RepeatedVariableNameInPattern(var_name.clone()));
                }
                let (want_type_instance, have_type_instance) = self
                    .create_inference_variable_want_have_type_instances_at_current_scope_depth();
                var_have_types.push((var_name.clone(), have_type_instance));
                Ok(want_type_instance)
            }
            Pattern::Tuple(pattern_elements) => {
                let element_want_types: Vec<WantTypeInstance> = pattern_elements
                    .iter()
                    .map(|element| {
                        self.do_construct_pattern_want_type_instance_and_variable_have_types_at_current_scope_depth(
                            var_have_types,
                            element,
                        )
                    })
                    .collect::<Result<Vec<WantTypeInstance>, Error>>()?;
                Ok(WantTypeInstance::tuple(element_want_types))
            }
        }
    }

    /* Wrap variable registration around expression checks. */

    fn with_vars_check_expr(
        &mut self,
        var_types: Vec<VariableBinding>,
        check_type: CheckType,
        expr: &Expr,
    ) -> Result<(), Error> {
        self.with_vars(var_types, |inner_self| {
            inner_self.check_expr(check_type, expr)
        })
    }

    fn with_vars_check_expr_want_type(
        &mut self,
        var_types: Vec<VariableBinding>,
        expr_want_type_instance: WantTypeInstance,
        expr: &Expr,
    ) -> Result<(), Error> {
        self.with_vars(var_types, |inner_self| {
            inner_self.check_expr_want_type(expr_want_type_instance, expr)
        })
    }

    fn with_vars_check_expr_type_decl(
        &mut self,
        var_types: Vec<VariableBinding>,
        type_decl: TypeDecl,
        expr: &Expr,
    ) -> Result<(), Error> {
        self.with_vars(var_types, |inner_self| {
            inner_self.check_expr_type_decl(type_decl, expr)
        })
    }

    fn with_vars_infer_expr_type(
        &mut self,
        var_types: Vec<VariableBinding>,
        expr: &Expr,
    ) -> Result<HaveTypeInstance, Error> {
        self.with_vars(var_types, |inner_self| inner_self.infer_expr_type(expr))
    }

    /* with_vars is similar to with_pattern_element in that it makes variable names
    optional and will simply not push absent names onto the active variables
    stack. */

    fn with_vars<F, X>(&mut self, var_types: Vec<VariableBinding>, inner: F) -> Result<X, Error>
    where
        F: FnOnce(&mut Self) -> Result<X, Error>,
    {
        let old_height = self.vars.len();

        // Adding variable bindings to the stack can expose those variables
        // to other uses which can create risks for skolem exposure.

        for (_, var_type) in &var_types {
            self.mark_variable_type_reachable_from_current_scope(var_type)?
        }

        for (var_name, var_type) in var_types {
            self.vars.push((var_name, var_type));
        }

        let rx = inner(self);

        self.vars.truncate(old_height);

        rx
    }

    fn mark_variable_type_reachable_from_current_scope(
        &mut self,
        var_type: &VariableType,
    ) -> Result<(), Error> {
        match var_type {
            VariableType::Declaration(type_decl) => {
                self.mark_type_decl_reachable_from_current_scope(type_decl)
            }
            VariableType::HaveInstance(have_type_instance) => {
                self.mark_have_type_instance_reachable_from_current_scope(have_type_instance)
            }
            VariableType::PatternProjection(_, _, base_variable_type) => {
                self.mark_variable_type_reachable_from_current_scope(base_variable_type)
            }
            VariableType::IllegalRecursion => Ok(()),
        }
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

/* Type Logic Context bridge code. See notes above about the use of UnsafeCell to allow re-entrant logic. */

/* Type instance creation */

impl<'a, ENV: EnvLookup> Context<'a, ENV> {
    /* Create an inference variable at the current type scope. */
    fn create_inference_variable_want_have_type_instances_at_current_scope_depth(
        &mut self,
    ) -> (WantTypeInstance, HaveTypeInstance) {
        self.type_logic_context
            .get_mut()
            .create_inference_variable_want_have_type_instances_at_current_scope_depth()
    }

    fn with_unresolved_inference_at_current_scope_depth<F>(
        &mut self,
        inner: F,
    ) -> Result<HaveTypeInstance, Error>
    where
        F: FnOnce(&mut Self, UnresolvedInference) -> Result<(), Error>,
    {
        // See notes above about our use of unsafe when using scoped operations for the
        // type logic context.
        let type_logic_context = unsafe { &mut *self.type_logic_context.get() };
        type_logic_context.with_unresolved_inference_at_current_scope_depth(
            |_, unresolved_inference| inner(self, unresolved_inference),
        )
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
                self.with_active_type_vars(variable_replacements, |inner_self| {
                    inner(inner_self, want_type_instance)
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

    /* Split a function have instance into a parameter that we want and a result that we have. */

    fn split_function_have_type_instance(
        &mut self,
        fn_have_type_instance: HaveTypeInstance,
    ) -> Result<(WantTypeInstance, HaveTypeInstance), Error> {
        self.type_logic_context
            .get_mut()
            .split_function_have_type_instance(fn_have_type_instance)
    }

    /* Split a want type instance into a paramter and a result want type instance.
    Further split the parameter type instance into a set of variable bindings. */

    fn with_split_function_want_type_instance<F>(
        &mut self,
        fn_want_type_instance: WantTypeInstance,
        inner: F,
    ) -> Result<(), Error>
    where
        F: FnOnce(&mut Self, HaveTypeInstance, WantTypeInstance) -> Result<(), Error>,
    {
        let type_logic_context = unsafe { &mut *self.type_logic_context.get() };
        type_logic_context.with_split_function_want_type_instance(
            fn_want_type_instance,
            |_, param_have_type_instance, result_want_type_instance| {
                inner(self, param_have_type_instance, result_want_type_instance)
            },
        )
    }

    fn with_split_tuple_want_type_instance<F>(
        &mut self,
        tuple_size: usize,
        tuple_want_type_instance: WantTypeInstance,
        inner: F,
    ) -> Result<(), Error>
    where
        F: FnOnce(&mut Self, Vec<WantTypeInstance>) -> Result<(), Error>,
    {
        let type_logic_context = unsafe { &mut *self.type_logic_context.get() };
        type_logic_context.with_split_tuple_want_type_instance(
            tuple_size,
            tuple_want_type_instance,
            |_, split_want_type_instances| inner(self, split_want_type_instances),
        )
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

    fn instantiate_type_decl_unscoped(&mut self, type_decl: &TypeDecl) -> HaveTypeInstance {
        self.type_logic_context
            .get_mut()
            .instantiate_type_decl_unscoped(type_decl)
    }

    fn instantiate_const(&mut self, type_name: &TypeName) -> HaveTypeInstance {
        HaveTypeInstance::named(type_name.clone())
    }

    fn bool_want_type_instance(&mut self) -> WantTypeInstance {
        WantTypeInstance::named(TypeName::new("Bool"))
    }

    fn unit_have_type_instance(&mut self) -> HaveTypeInstance {
        HaveTypeInstance::unit()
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

    fn instantiate_global_type_decl_unscoped(
        &mut self,
        global_type_decl: &GlobalTypeDecl,
    ) -> HaveTypeInstance {
        self.type_logic_context
            .get_mut()
            .instantiate_global_type_decl_unscoped(global_type_decl)
    }

    /* Convert back from a type instance to a global type declaration */

    fn generalize_type_instance(&mut self, have_type_instance: HaveTypeInstance) -> GlobalTypeDecl {
        self.type_logic_context
            .get_mut()
            .generalize_type_instance(have_type_instance)
    }

    /* Mark a type declaration reachable from the current scope. */
    fn mark_type_decl_reachable_from_current_scope(
        &mut self,
        type_decl: &TypeDecl,
    ) -> Result<(), Error> {
        self.type_logic_context
            .get_mut()
            .mark_type_decl_reachable_from_current_scope(type_decl)
    }

    /* Mark a have type instance reachable from the current scope. */
    fn mark_have_type_instance_reachable_from_current_scope(
        &mut self,
        have_type_instance: &HaveTypeInstance,
    ) -> Result<(), Error> {
        self.type_logic_context
            .get_mut()
            .mark_have_type_instance_reachable_from_current_scope(have_type_instance)
    }
}
