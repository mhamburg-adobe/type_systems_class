/* Type Checker */

use crate::expr;
use crate::global_type_decl::GlobalTypeDecl;
use crate::names::{TypeName, ValueName};
use crate::type_logic;
use expr::{Expr, Pattern, PatternElement};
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
    LetUnitIsNonSensical,
    LetThatDoesNotDefineVariablesIsNotUseful,
    RepeatedVariableNameInTuple(ValueName),
    Internal(InternalError),
}

/* The following errors should not happen and should in theory be eligible for
handling with panics. That said, this code has been written to clean up and
we can just fail to complete the computation and report the error. With more
testing experience, it may be worthwhile to convert these into panics. */

#[derive(Debug)]
pub enum InternalError {
    VariableNotFound(ValueName),
}

/* The primary entry point checks a value definition. */

pub fn check_value_definition(
    value_name: &ValueName,
    opt_global_type_decl: Option<&GlobalTypeDecl>,
    def_expr: &Expr,
) -> Result<GlobalTypeDecl, Error> {
    let mut ctx = Context::new();

    match (opt_global_type_decl, allow_recursion(def_expr)) {
        (Some(global_type_decl), true) => {
            let local_type_decl =
                ctx.import_global_type_decl_as_lexical_type_decl(global_type_decl);
            let var_type = VariableType::Declaration(local_type_decl.clone());
            ctx.with_var_check_expr_type_decl(
                value_name.clone(),
                var_type,
                local_type_decl,
                def_expr,
            )?;
            Ok(global_type_decl.clone())
        }
        (Some(global_type_decl), false) => {
            let local_type_decl =
                ctx.import_global_type_decl_as_lexical_type_decl(global_type_decl);
            ctx.with_var_check_expr_type_decl(
                value_name.clone(),
                VariableType::IllegalRecursion,
                local_type_decl,
                def_expr,
            )?;
            Ok(global_type_decl.clone())
        }
        (None, false) => {
            let inferred_type = ctx.with_var_infer_expr_type(
                value_name.clone(),
                VariableType::IllegalRecursion,
                def_expr,
            )?;
            Ok(ctx.generalize_type_instance(inferred_type))
        }
        (None, true) => {
            let var_type_instance = ctx.create_inference_variable_type_instance();
            ctx.with_var_check_expr_type(
                value_name.clone(),
                VariableType::Instance(var_type_instance.clone()),
                var_type_instance.clone(),
                def_expr,
            )?;
            Ok(ctx.generalize_type_instance(var_type_instance))
        }
    }
}

/* When we are reasoning about types, we use type expressions extended
with inference variables and skolem constants. Inference variables
represent types to be solved for. Skolem constants represent specific
but unknown types. These have no (free) type variables. */

use type_logic::{TypeDecl, TypeInstance, UnresolvedInference, WantTypeInstance};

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

/* Convert a want type info a type expression we could later check against.
This consumes the want type because we may need to consume an unresolved
inference. */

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
    vars: Vec<(ValueName, VariableType)>,
}

impl Context {
    fn new() -> Self {
        Self {
            type_logic_context: type_logic::Context::new().into(),
            vars: Vec::with_capacity(16),
        }
    }

    /* We can also go the other way. This should only be used at the top level of the logic
    as it assumes all type inference variable binding is complete. It will generate type
    variables for any unresolved inference variables since these can apparently be
    instantiates with any typ4. */

    /* We can also convert a lexical GlobalTypeDecl into a TypeDecl replacing any type
    variables already in scope with their current binding. */

    fn import_global_type_decl_as_lexical_type_decl(
        &mut self,
        global_type_decl: &GlobalTypeDecl,
    ) -> TypeDecl {
        self.type_logic_context
            .get_mut()
            .import_global_type_decl_as_lexical_type_decl(global_type_decl)
    }

    /* We now have the pieces we need in order to handle variable instantiation. */

    fn instantiate_local(&mut self, local_name: &ValueName) -> Result<TypeInstance, Error> {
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
            Some(VariableType::Declaration(type_decl)) => {
                Ok(self.instantiate_type_decl(&type_decl))
            }
            Some(VariableType::IllegalRecursion) => {
                Err(Error::Ext(ErrorExt::IllegalRecursion(local_name.clone())))
            }
        }
    }

    fn infer_expr_type(&mut self, expr: &Expr) -> Result<TypeInstance, Error> {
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
            inner_ctx.check_expr(CheckType::Check(want_type_instance), expr)
        })
    }

    fn check_expr(&mut self, check_type: CheckType, expr: &Expr) -> Result<(), Error> {
        use Expr as E;
        match expr {
            E::Local(local_name) => {
                let instantiated = self.instantiate_local(local_name)?;
                self.check_have_type(check_type, instantiated)
            }
            E::Const(type_name) => {
                let instantiated = self.instantiate_const(type_name);
                self.check_have_type(check_type, instantiated)
            }
            E::Global(_, global_type_decl) => {
                let instantiated = self.instantiate_global_type_decl(global_type_decl);
                self.check_have_type(check_type, instantiated)
            }
            E::Unit => {
                let unit_type_instance = self.unit_type_instance();
                self.check_have_type(check_type, unit_type_instance)
            }
            E::Tuple(element_exprs) => self.check_tuple(check_type, element_exprs),
            E::IfThenElse(if_expr) => {
                self.check_bool(&if_expr.cond_expr)?;
                check_type.eval_with_type_instance(|check_type_instance| {
                    self.check_expr_type(check_type_instance.clone(), &if_expr.consequent_expr)?;
                    self.check_expr_type(check_type_instance, &if_expr.alternative_expr)
                })
            }
            E::Apply(apply_expr) => check_type.eval_with_type_instance(|result_type_instance| {
                let param_type_instance = self.create_inference_variable_type_instance();
                let fn_type_instance = self
                    .create_func_type_instance(param_type_instance.clone(), result_type_instance);
                self.check_expr_type(fn_type_instance, &apply_expr.fn_expr)?;
                self.check_expr_type(param_type_instance, &apply_expr.arg_expr)
            }),
            E::Lambda(lambda_expr) => {
                self.check_lambda(check_type, &lambda_expr.param_name, &lambda_expr.body_expr)
            }
            E::LetPat(let_pat_expr) => match &let_pat_expr.pattern {
                Pattern::Unit => Err(Error::Ext(ErrorExt::LetUnitIsNonSensical)),
                Pattern::Simple(PatternElement::Blank(_)) => Err(Error::Ext(
                    ErrorExt::LetThatDoesNotDefineVariablesIsNotUseful,
                )),
                Pattern::Simple(PatternElement::Var(var_name)) => self.check_let_var(
                    check_type,
                    var_name.clone(),
                    &let_pat_expr.opt_type_decl,
                    &let_pat_expr.def_expr,
                    &let_pat_expr.body_expr,
                ),
                Pattern::Tuple(elements) => self.check_let_tuple(
                    check_type,
                    elements,
                    &let_pat_expr.opt_type_decl,
                    &let_pat_expr.def_expr,
                    &let_pat_expr.body_expr,
                ),
            },
        }
    }

    fn check_tuple(&mut self, check_type: CheckType, element_exprs: &[Expr]) -> Result<(), Error> {
        match check_type {
            CheckType::Infer(unresolved_inference) => {
                let inferred_element_type_instances = element_exprs
                    .iter()
                    .map(|element_expr| self.infer_expr_type(element_expr))
                    .collect::<Result<Vec<TypeInstance>, Error>>()?;
                let tuple_type_instance =
                    self.create_tuple_type_instance(inferred_element_type_instances);
                self.resolve_inference_variable(unresolved_inference, tuple_type_instance)
            }
            CheckType::Check(want_type_instance) => {
                self.with_split_want_tuple(
                    element_exprs.len(),
                    want_type_instance,
                    |inner_ctx, element_type_instances| {
                        // Check each element. split_tuple should have ensured that the counts match.
                        assert!(element_exprs.len() == element_type_instances.len());
                        for (expr, expr_type_instance) in
                            element_exprs.iter().zip(element_type_instances.iter())
                        {
                            // We need to clone because we may not own the slice inside element_type_instances.
                            inner_ctx.check_expr_type(expr_type_instance.clone(), expr)?;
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
        check_type: CheckType,
        param_name: &ValueName,
        body_expr: &Expr,
    ) -> Result<(), Error> {
        match check_type {
            CheckType::Infer(unresolved_inference) => {
                // We create the param and result types and then use inference to fill them in.
                let param_type_instance = self.create_inference_variable_type_instance();
                let result_type_instance = self.with_var_infer_expr_type(
                    param_name.clone(),
                    VariableType::Instance(param_type_instance.clone()),
                    body_expr,
                )?;
                let func_type_instance =
                    self.create_func_type_instance(param_type_instance, result_type_instance);
                self.resolve_inference_variable(unresolved_inference, func_type_instance)
            }
            CheckType::Check(want_type_instance) => {
                // We split the want type as a function and then check its logic.
                self.with_split_want_function(
                    want_type_instance,
                    |inner_ctx, param_type_instance, result_type_instance| {
                        inner_ctx.with_var_check_expr_type(
                            param_name.clone(),
                            VariableType::Instance(param_type_instance),
                            result_type_instance,
                            body_expr,
                        )
                    },
                )
            }
        }
    }

    fn check_let_var(
        &mut self,
        check_type: CheckType,
        var_name: ValueName,
        opt_var_global_type_decl: &Option<GlobalTypeDecl>,
        def_expr: &Expr,
        body_expr: &Expr,
    ) -> Result<(), Error> {
        let opt_var_type_decl = opt_var_global_type_decl.as_ref().map(|global_type_decl| {
            self.import_global_type_decl_as_lexical_type_decl(global_type_decl)
        });

        /* In the cases where we are checking while having a declared type, we could check the body first
        to make maximal use of the declared type. We choose not to in order to keep consistent data flow.
        This means that the only decisions are around whether we have a defined var type and whether or
        not we allow recursion. */

        match (opt_var_type_decl, allow_recursion(def_expr)) {
            (Some(var_type_decl), false) => {
                // Type declaration. Non-recursive.
                // We could choose in the checking case to process the body first in order to push
                // more information up stream, but we choose to be consistent in order of processing
                // for definitions.
                let body_var_type = VariableType::Declaration(var_type_decl.clone());
                self.with_var_check_expr_type_decl(
                    var_name.clone(),
                    VariableType::IllegalRecursion,
                    var_type_decl,
                    def_expr,
                )?;
                self.with_var_check_expr(var_name, body_var_type, check_type, body_expr)
            }
            (Some(var_type_decl), true) => {
                // Type declaration. Recursive.
                let var_type = VariableType::Declaration(var_type_decl.clone());
                self.with_var_check_expr_type_decl(
                    var_name.clone(),
                    var_type.clone(),
                    var_type_decl,
                    def_expr,
                )?;
                self.with_var_check_expr(var_name, var_type, check_type, body_expr)
            }
            (None, false) => {
                // No type declaration. Non-recursive.
                let inferred_var_type = self.with_var_infer_expr_type(
                    var_name.clone(),
                    VariableType::IllegalRecursion,
                    def_expr,
                )?;
                self.with_var_check_expr(
                    var_name,
                    VariableType::Instance(inferred_var_type),
                    check_type,
                    body_expr,
                )
            }
            (None, true) => {
                // No type declaration. Recursive.
                let var_type_instance = self.create_inference_variable_type_instance();
                let var_type = VariableType::Instance(var_type_instance.clone());
                self.with_var_check_expr_type(
                    var_name.clone(),
                    var_type.clone(),
                    var_type_instance,
                    def_expr,
                )?;
                self.with_var_check_expr(var_name, var_type, check_type, body_expr)
            }
        }
    }

    fn split_type_decl_tuple(
        &mut self,
        count: usize,
        type_decl: TypeDecl,
    ) -> Result<Vec<TypeDecl>, Error> {
        self.type_logic_context
            .get_mut()
            .split_type_decl_tuple(count, type_decl)
    }

    /* Given a type declaration for a tuple and a vector of element names (including optional names), build
    a vector of names paired with type declarations encapsulated as variable types. For missing names, we
    drop them from the vector.. */

    fn build_variable_bindings_tuple_type_decl(
        &mut self,
        tuple_type_decl: TypeDecl,
        element_names: &[Option<ValueName>],
    ) -> Result<Vec<(ValueName, VariableType)>, Error> {
        let element_type_decls =
            self.split_type_decl_tuple(element_names.len(), tuple_type_decl)?;
        let element_names_and_types = element_type_decls
            .iter()
            .zip(element_names)
            .filter_map(|(type_decl, opt_name)| {
                opt_name.as_ref().map(|var_name| {
                    (
                        var_name.clone(),
                        VariableType::Declaration(type_decl.clone()),
                    )
                })
            })
            .collect::<Vec<_>>();
        Ok(element_names_and_types)
    }

    fn create_inference_variables_for_element_names(
        &mut self,
        element_names: &[Option<ValueName>],
    ) -> Vec<(Option<ValueName>, TypeInstance)> {
        element_names
            .iter()
            .map(|opt_element_name| {
                (
                    opt_element_name.clone(),
                    self.create_inference_variable_type_instance(),
                )
            })
            .collect::<Vec<_>>()
    }

    /* The let tuple case is pretty much the same as let_var except that we never infer but always check.  */

    fn check_let_tuple(
        &mut self,
        check_type: CheckType,
        elements: &[PatternElement],
        opt_tuple_global_type_decl: &Option<GlobalTypeDecl>,
        def_expr: &Expr,
        body_expr: &Expr,
    ) -> Result<(), Error> {
        let opt_tuple_type_decl = opt_tuple_global_type_decl.as_ref().map(|global_type_decl| {
            self.import_global_type_decl_as_lexical_type_decl(global_type_decl)
        });

        let element_names: Vec<Option<ValueName>> = elements
            .iter()
            .map(|element| match element {
                PatternElement::Blank(..) => None,
                PatternElement::Var(var_name) => Some(var_name.clone()),
            })
            .collect::<Vec<Option<ValueName>>>();

        if element_names.iter().all(Option::is_none) {
            return Err(Error::Ext(
                ErrorExt::LetThatDoesNotDefineVariablesIsNotUseful,
            ));
        }

        // Check for duplicate names.

        let variable_names = element_names.iter().flatten().cloned().collect::<Vec<_>>();

        for idx in 0..variable_names.len() {
            let var_name = &variable_names[idx];
            if variable_names[0..idx].contains(var_name) {
                return Err(Error::Ext(ErrorExt::RepeatedVariableNameInTuple(
                    var_name.clone(),
                )));
            }
        }

        /* In the cases where we are checking while having a declared type, we could check the body first
        to make maximal use of the declared type. We choose not to in order to keep consistent data flow.
        This means that the only decisions are around whether we have a defined var type and whether or
        not we allow recursion. */

        match (opt_tuple_type_decl, allow_tuple_recursion(def_expr)) {
            (Some(tuple_type_decl), false) => {
                let var_names_and_types = self.build_variable_bindings_tuple_type_decl(
                    tuple_type_decl.clone(),
                    &element_names,
                )?;
                self.with_vars_check_expr_type_decl(
                    &disallow_recursion(&var_names_and_types),
                    tuple_type_decl,
                    def_expr,
                )?;
                self.with_vars_check_expr(&var_names_and_types, check_type, body_expr)
            }
            (Some(tuple_type_decl), true) => {
                // Type declaration. Recursive.
                let var_names_and_types = self.build_variable_bindings_tuple_type_decl(
                    tuple_type_decl.clone(),
                    &element_names,
                )?;
                self.with_vars_check_expr_type_decl(
                    &var_names_and_types,
                    tuple_type_decl,
                    def_expr,
                )?;
                self.with_vars_check_expr(&var_names_and_types, check_type, body_expr)
            }
            (None, false) => {
                // No type declaration. Non-recursive. Use type instances to create def_type and transfer
                // types from definition to body.
                let element_names_and_inference_vars =
                    self.create_inference_variables_for_element_names(&element_names);
                let def_type = self.create_def_tuple(&element_names_and_inference_vars);
                let var_names_and_types: Vec<(ValueName, VariableType)> =
                    element_names_and_inference_vars
                        .iter()
                        .filter_map(|(opt_var_name, type_instance)| {
                            opt_var_name.as_ref().map(|var_name| {
                                (
                                    var_name.clone(),
                                    VariableType::Instance(type_instance.clone()),
                                )
                            })
                        })
                        .collect::<Vec<_>>();
                self.with_vars_check_expr_type(
                    &disallow_recursion(&var_names_and_types),
                    def_type,
                    def_expr,
                )?;
                self.with_vars_check_expr(&var_names_and_types, check_type, body_expr)
            }
            (None, true) => {
                // No type declaration. Recursive.
                // Same as the non-recursive case but we use the same variable types for
                // the definition and the body.
                let element_names_and_inference_vars =
                    self.create_inference_variables_for_element_names(&element_names);
                let def_type = self.create_def_tuple(&element_names_and_inference_vars);
                let var_names_and_types: Vec<(ValueName, VariableType)> =
                    element_names_and_inference_vars
                        .iter()
                        .filter_map(|(opt_var_name, type_instance)| {
                            opt_var_name.as_ref().map(|var_name| {
                                (
                                    var_name.clone(),
                                    VariableType::Instance(type_instance.clone()),
                                )
                            })
                        })
                        .collect::<Vec<_>>();
                self.with_vars_check_expr_type(&var_names_and_types, def_type, def_expr)?;
                self.with_vars_check_expr(&var_names_and_types, check_type, body_expr)
            }
        }
    }

    fn create_def_tuple(
        &self,
        element_names_and_types: &[(Option<ValueName>, TypeInstance)],
    ) -> TypeInstance {
        let tuple_elements = element_names_and_types
            .iter()
            .map(|(_, type_instance)| type_instance.clone())
            .collect::<Vec<_>>();
        self.create_tuple_type_instance(tuple_elements)
    }

    fn with_var_check_expr(
        &mut self,
        var_name: ValueName,
        var_type: VariableType,
        check_type: CheckType,
        expr: &Expr,
    ) -> Result<(), Error> {
        self.with_var(var_name, var_type, |inner_ctx| {
            inner_ctx.check_expr(check_type, expr)
        })
    }

    fn with_vars_check_expr(
        &mut self,
        var_names_and_types: &[(ValueName, VariableType)],
        check_type: CheckType,
        expr: &Expr,
    ) -> Result<(), Error> {
        self.with_vars(var_names_and_types, |inner_ctx| {
            inner_ctx.check_expr(check_type, expr)
        })
    }

    fn with_var_infer_expr_type(
        &mut self,
        var_name: ValueName,
        var_type: VariableType,
        expr: &Expr,
    ) -> Result<TypeInstance, Error> {
        self.with_var(var_name, var_type, |inner_ctx| {
            inner_ctx.infer_expr_type(expr)
        })
    }

    fn check_expr_type_decl(&mut self, type_decl: TypeDecl, def_expr: &Expr) -> Result<(), Error> {
        self.with_skolemized_type_decl(&type_decl, |inner_ctx2, skolemized_var_type_instance| {
            inner_ctx2.check_expr_type(skolemized_var_type_instance, def_expr)
        })
    }

    fn with_vars_check_expr_type(
        &mut self,
        var_names_and_types: &[(ValueName, VariableType)],
        expr_type_instance: TypeInstance,
        expr: &Expr,
    ) -> Result<(), Error> {
        self.with_vars(var_names_and_types, |inner_ctx| {
            inner_ctx.check_expr_type(expr_type_instance, expr)
        })
    }

    fn with_var_check_expr_type(
        &mut self,
        var_name: ValueName,
        var_type: VariableType,
        expr_type_instance: TypeInstance,
        expr: &Expr,
    ) -> Result<(), Error> {
        self.with_var(var_name, var_type, |inner_ctx| {
            inner_ctx.check_expr_type(expr_type_instance, expr)
        })
    }

    fn with_vars_check_expr_type_decl(
        &mut self,
        var_names_and_types: &[(ValueName, VariableType)],
        type_decl: TypeDecl,
        expr: &Expr,
    ) -> Result<(), Error> {
        self.with_vars(var_names_and_types, |inner_ctx| {
            inner_ctx.check_expr_type_decl(type_decl, expr)
        })
    }

    fn with_var_check_expr_type_decl(
        &mut self,
        var_name: ValueName,
        variable_type: VariableType,
        type_decl: TypeDecl,
        expr: &Expr,
    ) -> Result<(), Error> {
        self.with_var(var_name, variable_type, |inner_ctx| {
            inner_ctx.check_expr_type_decl(type_decl, expr)
        })
    }

    fn check_bool(&mut self, expr: &Expr) -> Result<(), Error> {
        let bool_type_instance = self.bool_type_instance();
        self.check_expr_type(bool_type_instance, expr)
    }

    fn check_have_type(
        &mut self,
        check_type: CheckType,
        have_type_instance: TypeInstance,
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

    fn with_var<F, X>(
        &mut self,
        var_name: ValueName,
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

    fn with_vars<F, X>(
        &mut self,
        var_names_and_types: &[(ValueName, VariableType)],
        inner: F,
    ) -> Result<X, Error>
    where
        F: FnOnce(&mut Self) -> Result<X, Error>,
    {
        let old_height = self.vars.len();
        for (var_name, var_type) in var_names_and_types.iter() {
            self.vars.push((var_name.clone(), var_type.clone()));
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
    matches!(expr, Expr::Lambda(..))
}

/* When dealing with tuples, we allow recursion if the expression is
a tuple of expressions that allow recursion. */

fn allow_tuple_recursion(expr: &Expr) -> bool {
    if let Expr::Tuple(elements) = expr {
        elements.iter().all(allow_recursion)
    } else {
        false
    }
}

fn disallow_recursion(
    body_var_names_and_types: &[(ValueName, VariableType)],
) -> Vec<(ValueName, VariableType)> {
    body_var_names_and_types
        .iter()
        .map(|(var_name, _)| (var_name.clone(), VariableType::IllegalRecursion))
        .collect::<Vec<_>>()
}

/* Type Logic Context bridge code */

impl Context {
    fn create_func_type_instance(
        &self,
        param_type_instance: TypeInstance,
        result_type_instance: TypeInstance,
    ) -> TypeInstance {
        TypeInstance::func(param_type_instance, result_type_instance)
    }

    fn create_tuple_type_instance(&self, elements: Vec<TypeInstance>) -> TypeInstance {
        TypeInstance::tuple(elements)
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

    fn with_unresolved_inference<F>(&mut self, inner: F) -> Result<TypeInstance, Error>
    where
        F: FnOnce(&mut Self, UnresolvedInference) -> Result<(), Error>,
    {
        // See notes above about our use of unsafe when using scoped operations for the
        // type logic context.
        let type_logic_context = unsafe { &mut *self.type_logic_context.get() };
        type_logic_context
            .with_unresolved_inference(|_, unresolved_inference| inner(self, unresolved_inference))
    }

    fn create_inference_variable_type_instance(&mut self) -> TypeInstance {
        self.type_logic_context
            .get_mut()
            .create_inference_variable_type_instance()
    }

    /* Resolve an unresolved inference variable thereby eating the unresolved inference. */
    fn resolve_inference_variable(
        &mut self,
        unresolved_inference: UnresolvedInference,
        resolution: TypeInstance,
    ) -> Result<(), Error> {
        self.type_logic_context
            .get_mut()
            .resolve_unresolved_inference(unresolved_inference, resolution)
    }

    /* Take a local type decl and convert it int a type instance by skolemizing the
    type variables referenced in the type decl and pushing them onto the type variable
    stack. The stack will be cleaned up when we exit. Because the inner function returns
    () if it succeeds, we cannot have any skolem leakage through this function. */

    fn with_skolemized_type_decl<F>(&mut self, type_decl: &TypeDecl, inner: F) -> Result<(), Error>
    where
        F: FnOnce(&mut Self, TypeInstance) -> Result<(), Error>,
    {
        let type_logic_context = unsafe { &mut *self.type_logic_context.get() };
        type_logic_context.with_skolemized_type_decl(
            type_decl,
            |_, variable_replacements, skolemized_type_instance| {
                self.with_active_type_vars(variable_replacements, |inner_ctx| {
                    inner(inner_ctx, skolemized_type_instance)
                })
            },
        )
    }

    /* Push type variables. */

    fn with_active_type_vars<R, F>(
        &mut self,
        new_active_type_vars: &[type_logic::ActiveTypeVarEntry],
        inner: F,
    ) -> R
    where
        F: FnOnce(&mut Self) -> R,
    {
        let type_logic_context = unsafe { &mut *self.type_logic_context.get() };
        type_logic_context.with_active_type_vars(new_active_type_vars, |_| inner(self))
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
        F: FnOnce(&mut Self, TypeInstance, TypeInstance) -> Result<(), Error>,
    {
        let type_logic_context = unsafe { &mut *self.type_logic_context.get() };
        type_logic_context.with_split_want_function(
            fn_want_type_instance,
            |_, param_type_instance, result_type_instance| {
                inner(self, param_type_instance, result_type_instance)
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
        F: FnOnce(&mut Self, Rc<[TypeInstance]>) -> Result<(), Error>,
    {
        let type_logic_context = unsafe { &mut *self.type_logic_context.get() };
        type_logic_context.with_split_want_tuple(
            tuple_size,
            tuple_want_type_instance,
            |_, elements| inner(self, elements),
        )
    }

    /* Convert the free type variables in a declaration to type inference variables. */

    fn instantiate_type_decl(&mut self, type_decl: &TypeDecl) -> TypeInstance {
        self.type_logic_context
            .get_mut()
            .instantiate_type_decl(type_decl)
    }

    fn instantiate_const(&mut self, type_name: &TypeName) -> TypeInstance {
        self.type_logic_context
            .get_mut()
            .instantiate_const(type_name)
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
        have_type_instance: TypeInstance,
    ) -> Result<(), Error> {
        self.type_logic_context
            .get_mut()
            .check_want_have(want_type_instance, have_type_instance)
    }

    /* Instantiate a global type decl independent of the type variable stack. */

    fn instantiate_global_type_decl(&mut self, global_type_decl: &GlobalTypeDecl) -> TypeInstance {
        self.type_logic_context
            .get_mut()
            .instantiate_global_type_decl(global_type_decl)
    }

    /* Convert back from a type instance to a global type declaration */

    fn generalize_type_instance(&mut self, instance_type: TypeInstance) -> GlobalTypeDecl {
        self.type_logic_context
            .get_mut()
            .generalize_type_instance(instance_type)
    }
}
