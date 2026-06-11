/* Type Checker */

use crate::lambda;
use crate::syntax::{TypeName, TypeVarName};
use crate::type_expr::TypeExpr;
use lambda::Expr;
use lambda::LocalName;
use std::rc::Rc;
use std::collections::HashMap;

pub enum Error {
    NotAFunction(MetaVarTypeExpr),
    NotATuple(MetaVarTypeExpr),
    TupleSizeMismatch { want: usize, have: usize },
    IllegalRecursion(LocalName),
    Internal(InternalError),
    Unification(UnificationError),
}

pub enum UnificationError {
    CircularTypeResolution,
    SkolemEscape,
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
            /* We need to create the inference variable to generalize, the variable type to use
            while checking def_expr, and the want type to use differently depending on whether or
            not we allow recursion. */
            let (inference_variable, variable_type, want_type) = if allow_recursion(def_expr) {
                let inference_variable = ctx.create_inference_variable_type_expr();
                (
                    inference_variable.clone(),
                    VariableType::Instance(inference_variable.clone()),
                    WantType::Check(inference_variable),
                )
            } else {
                let inference_id = ctx.create_inference_id();
                let inference_variable = create_type_expr_for_inference_id(inference_id);
                (
                    inference_variable,
                    VariableType::IllegalRecursion,
                    WantType::Infer(inference_id),
                )
            };
            ctx.check_with_var_expr(want_type, local_name, variable_type, def_expr)?;
            Ok(ctx.generalize_type_instance(&inference_variable))
        }
    }
}

/* When we are reasoning about types, we use type instance expressions. These
have no free type variables. They do have instances to be solved for and
skolem constants representing specific but unknown types. */

type MetaVarTypeExpr = TypeExpr<MetaVar>;

#[derive(Clone)]
enum MetaVar {
    Inference(InferenceId),
    Skolem(SkolemConst),
}

impl MetaVarTypeExpr {
    fn meta_var(mv: MetaVar) -> Self {
        TypeExpr::ext(mv)
    }
}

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

#[derive(Clone)]
enum WantType {
    Infer(InferenceId),
    Check(MetaVarTypeExpr),
}

/* Convert a WantType to a MetaVarTypeExpr */

impl WantType {
    fn to_type_expr(self) -> MetaVarTypeExpr {
        match self {
            WantType::Infer(inference_id) => create_type_expr_for_inference_id(inference_id),
            WantType::Check(want_type_expr) => want_type_expr,
        }
    }
}

/* Inference variables are identified by an index into the inference entry vector in
the context. */

#[derive(Clone, Copy, PartialEq, Eq)]
struct InferenceId {
    id: usize,
}

impl std::hash::Hash for InferenceId {
    fn hash<H>(&self, state: &mut H)
    where
        H: std::hash::Hasher,
    {
        self.id.hash(state)
    }
}

/* Turn an inference id into a MetaVarTypeExpr. */

fn create_type_expr_for_inference_id(inference_id: InferenceId) -> MetaVarTypeExpr {
    MetaVarTypeExpr::ext(MetaVar::Inference(inference_id))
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

/* We track scope levels when reasoning. This is primarily used to detect skolem
escape. It could be used to do generalization at let statements. For inference
variables, we want to know what scope level they are reachable from. When a
variables is no longer reachable from the current scope or higher (i.e., lower level
number), then we know that there is no way to update it. Note that whole we
start out identifying reachability with the current level when creating variables,
as soon as we resolve a variable X any variables in its resolution are reachable
from X and hence reachable from the same level as X (or higher if it was already
reachable from higher). Skolem constants are only meaningful within the scope
where they were created and any scopes nested within that scope. To detect cases
where this would fail, skolem constants are tagged with the scope level at which they
were created and we need to make sure that they do not become reachable via inference
variables from an outer scope.

One consequence of this logic is that any inference variables that remain reachable
will have a reachable_from_level values that are less than or equal to the current
scope level.

This is also why we hide the inference variable used on the infer path within the
infer logic. This keeps the variable from escaping the inference except through
being used to resolve a variable in an outer scope which will result in its
reachable_from_level value being adjusted.

*/

type ScopeLevel = u32;

/* Skolems get assigned ids */

type SkolemId = u32;

/* Inference variables lead to inference entries which track the resolution if any
as well as the level from which they can be reached. */

struct InferenceEntry {
    reachable_from_level: ScopeLevel,
    opt_resolution: Option<MetaVarTypeExpr>,
}

/* Skolem constants are made unique by an id counter. We also track the level in the skolem
scope stack at which they are created so that we can detect skolem escapes.  */

#[derive(Clone)]
struct SkolemConst {
    level: ScopeLevel,
    id: u32,
    type_var_name: TypeVarName
}

struct Context {
    vars: Vec<(LocalName, VariableType)>,
    type_vars: Vec<(TypeVarName, MetaVar)>,
    inferences: Vec<InferenceEntry>,
    skolem_level: ScopeLevel,
    next_skolem_id: SkolemId,
}

impl Context {
    fn new() -> Self {
        Self {
            vars: Vec::with_capacity(16),
            type_vars: Vec::with_capacity(16),
            inferences: Vec::with_capacity(16),
            skolem_level: 0,
            next_skolem_id: 0,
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

    /* Create a skolem. This wraps the skolem in an InstanceExtension, but we do not
    know what the actual type expr type is because we do not know whether type variables
    are allowed. */

    fn create_skolem(&mut self, type_var_name: TypeVarName ) -> MetaVar {
        let sk = MetaVar::Skolem(SkolemConst {
            level: self.skolem_level,
            id: self.next_skolem_id,
            type_var_name
        });
        self.next_skolem_id += 1;
        sk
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

    fn generalize_type_instance(
        &mut self,
        instance_type: &MetaVarTypeExpr,
    ) -> lambda::TypeDecl {
        let pruned = self.prune_resolved_inferences(instance_type);
        let mut synthetic_variables : HashMap<InferenceId, lambda::TypeDeclExpr > = HashMap::new();
        let mut synthetic_counter = 0;
        let type_decl_expr = pruned.bind(&mut |mv| match mv {
            MetaVar::Inference(inference_id) => {
                if let Some(existing_synthetic) = synthetic_variables.get(inference_id) {
                    existing_synthetic.clone()
                } else {
                    synthetic_counter = synthetic_counter + 1;
                    let synthetic_name = TypeVarName::new(&format!("_{}", synthetic_counter ));
                    let decl_expr = lambda::TypeDeclExpr::type_var(synthetic_name);
                    synthetic_variables.insert(inference_id.clone(),decl_expr.clone());
                    decl_expr
                }
            }
            MetaVar::Skolem(SkolemConst{ id, type_var_name, .. }) => {
                let sk_type_var_name = TypeVarName::new(&format!("sk_{}_{}", id, type_var_name.get_text()));
                lambda::TypeDeclExpr::type_var(sk_type_var_name)
            }
        });
        lambda::TypeDecl{ type_decl_expr }
    }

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
        let old_skolem_level = self.skolem_level;
        // Increment the skolem scope level.
        self.skolem_level += 1;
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
                        let sk = self.create_skolem(type_var_name.clone());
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
        self.skolem_level = old_skolem_level;
        // Return the results from inner.
        rx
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
            None => Err(Error::Internal(InternalError::VariableNotFound(
                local_name.clone(),
            ))),
            Some(VariableType::Instance(instance)) => Ok(instance),
            Some(VariableType::Declaration(decl_type_expr)) => {
                Ok(self.instantiate_decl_type_expr(&decl_type_expr))
            }
            Some(VariableType::IllegalRecursion) => {
                Err(Error::IllegalRecursion(local_name.clone()))
            }
        }
    }

    fn instantiate_const(&mut self, type_name: &TypeName) -> MetaVarTypeExpr {
        MetaVarTypeExpr::named(type_name)
    }

    fn infer_expr_type(&mut self, expr: &Expr) -> Result<MetaVarTypeExpr, Error> {
        let inference_id = self.create_inference_id();
        self.check_expr(WantType::Infer(inference_id), expr)?;
        let pruned = self.prune(create_type_expr_for_inference_id(inference_id));
        Ok(pruned)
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
                let result_type_expr = want_type.to_type_expr();
                let check_result_type_expr = WantType::Check(result_type_expr);
                self.check_expr(check_result_type_expr.clone(), &if_expr.consequent_expr)?;
                self.check_expr(check_result_type_expr, &if_expr.alternative_expr)
            }
            E::Apply(apply_expr) => {
                let param_type_expr = self.create_inference_variable_type_expr();
                let result_type_expr = want_type.to_type_expr();
                let fn_type_expr = TypeExpr::func(param_type_expr.clone(), result_type_expr);
                self.check_expr(WantType::Check(fn_type_expr), &apply_expr.fn_expr)?;
                self.check_expr(WantType::Check(param_type_expr), &apply_expr.arg_expr)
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
            WantType::Infer(inference_id) => {
                let inferred_element_type_exprs = element_exprs
                    .iter()
                    .map(|element_expr| self.infer_expr_type(element_expr))
                    .collect::<Result<Vec<MetaVarTypeExpr>, Error>>()?;
                self.resolve_inference_variable(
                    inference_id,
                    MetaVarTypeExpr::Tuple(inferred_element_type_exprs.into()),
                )
            }
            WantType::Check(want_type_expr) => {
                let element_type_exprs = self.split_tuple(element_exprs.len(), want_type_expr)?;
                // Check each element. split_tuple should have ensured that the counts match.
                assert!(element_exprs.len() == element_type_exprs.len());
                for (expr, type_expr) in element_exprs.iter().zip(element_type_exprs.iter()) {
                    // We need to clone because we may not own the slice inside element_type_exprs.
                    self.check_expr(WantType::Check(type_expr.clone()), expr)?;
                }
                // If successful, report it
                Ok(())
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
            WantType::Infer(inference_id) => {
                // We create the param and result types and then use inference to fill them in.
                let param_type_expr = self.create_inference_variable_type_expr();
                let result_type_expr = self.with_var(
                    param_name.clone(),
                    VariableType::Instance(param_type_expr.clone()),
                    |ctx| ctx.infer_expr_type(body_expr),
                )?;
                self.resolve_inference_variable(
                    inference_id,
                    TypeExpr::func(param_type_expr, result_type_expr),
                )
            }
            WantType::Check(want_type_expr) => {
                // We split the want type as a function and then check its logic.
                let (param_type_expr, result_type_expr) = self.split_function(want_type_expr)?;
                self.with_var(
                    param_name.clone(),
                    VariableType::Instance(param_type_expr),
                    |ctx| ctx.check_expr(WantType::Check(result_type_expr), body_expr),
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
                        self.check_with_var_expr(want_type, var_name, body_var_type, body_expr)
                    }
                    WantType::Check(_) => {
                        // When checking we check the body before the def to make best use of the want_type.
                        self.check_with_var_expr(
                            want_type,
                            var_name.clone(),
                            body_var_type,
                            body_expr,
                        )?;
                        self.check_declared_var(var_name, var_decl_type_expr, def_expr)
                    }
                }
            }
            None => {
                let var_inference_id = self.create_inference_id();
                let var_type_expr = create_type_expr_for_inference_id(var_inference_id);
                let body_var_type = VariableType::Instance(var_type_expr.clone());
                let def_var_type = if allow_recursion(def_expr) {
                    body_var_type.clone()
                } else {
                    VariableType::IllegalRecursion
                };
                match want_type {
                    WantType::Infer(_) => {
                        // Inferencing both sides, so infer the def side first.
                        self.check_with_var_expr(
                            WantType::Infer(var_inference_id),
                            var_name.clone(),
                            def_var_type,
                            def_expr,
                        )?;
                        self.check_with_var_expr(want_type, var_name, body_var_type, body_expr)
                    }
                    WantType::Check(_) => {
                        // Inferfencing the definition but we have a specific type we are checking
                        // for the body so we process that first and let that push information
                        // back into the definition check.
                        self.check_with_var_expr(
                            want_type,
                            var_name.clone(),
                            body_var_type,
                            body_expr,
                        )?;
                        self.check_with_var_expr(
                            WantType::Check(var_type_expr),
                            var_name,
                            def_var_type,
                            def_expr,
                        )
                    }
                }
            }
        }
    }

    fn check_with_var_expr(
        &mut self,
        want_type: WantType,
        var_name: LocalName,
        var_type: VariableType,
        expr: &Expr,
    ) -> Result<(), Error> {
        self.with_var(var_name, var_type, |inner_ctx| {
            inner_ctx.check_expr(want_type, expr)
        })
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
            WantType::Infer(inference_id) => {
                self.resolve_inference_variable(inference_id, have_type_expr)
            }
            WantType::Check(want_type_expr) => {
                // Without higher-rank types, this just becomes unify
                self.unify_types(want_type_expr, have_type_expr)
            }
        }
    }

    fn unify_types(
        &mut self,
        type_expr_a: MetaVarTypeExpr,
        type_expr_b: MetaVarTypeExpr,
    ) -> Result<(), Error> {
        let pruned_a = self.prune(type_expr_a);
        let pruned_b = self.prune(type_expr_b);
        Err(Error::Internal(InternalError::NotYetImplemented))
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

    fn create_inference_id(&mut self) -> InferenceId {
        let inference_id = self.inferences.len();
        self.inferences.push(InferenceEntry {
            reachable_from_level: self.skolem_level,
            opt_resolution: None,
        });
        InferenceId { id: inference_id }
    }

    fn create_inference_metavar(&mut self) -> MetaVar {
        let inference_id = self.create_inference_id();
        MetaVar::Inference(inference_id)
    }

    fn create_inference_variable_type_expr(&mut self) -> MetaVarTypeExpr {
        let inference_id = self.create_inference_id();
        create_type_expr_for_inference_id(inference_id)
    }

    /* Resolve an inference variable by updating its entry in the inferences table. */

    fn resolve_inference_variable(
        &mut self,
        inference_id: InferenceId,
        resolution: MetaVarTypeExpr,
    ) -> Result<(), Error> {
        self.check_non_resolved(inference_id)?;
        self.check_acyclic(inference_id, &resolution)?;
        self.check_for_skolem_escape(
            self.inferences[inference_id.id].reachable_from_level,
            &resolution,
        )?;
        // We know that the resolution cannot contain any inference variables only
        // reachable from scope levels inside the current scope level. (See notes
        // above.) Hence, we only need to update levels if we the level we would
        // be propagating comes from outside the current scope level.
        let inference_variable_reachable_from_level =
            self.inferences[inference_id.id].reachable_from_level;
        if inference_variable_reachable_from_level < self.skolem_level {
            self.mark_reachable_from_level(inference_variable_reachable_from_level, &resolution);
        }
        // This should not have changed while doing the work above but we have left things editable, so
        // we double-check.
        self.check_non_resolved(inference_id)?;
        self.inferences[inference_id.id].opt_resolution = Some(resolution);
        Ok(())
    }

    fn check_non_resolved(&self, inference_id: InferenceId) -> Result<(), Error> {
        if self.inferences[inference_id.id].opt_resolution.is_some() {
            Err(Error::Internal(InternalError::AttemptToReresolve))
        } else {
            Ok(())
        }
    }

    /* We are about to resolve an inference variable with a type expression. We need to ensure that this
    does not create a cyclic type expression. */

    fn check_acyclic(
        &self,
        target_id: InferenceId,
        type_expr: &MetaVarTypeExpr,
    ) -> Result<(), Error> {
        // We need target_id to be non-resolved because otherwise the pruned iterator will forward
        // to its resolution.
        self.check_non_resolved(target_id)?;
        self.pruned_iter_type_expr(type_expr)
            .try_for_each(|mv| match mv {
                MetaVar::Inference(inference_id) => {
                    if *inference_id == target_id {
                        Err(Error::Unification(UnificationError::CircularTypeResolution))
                    } else {
                        Ok(())
                    }
                }
                _ => Ok(()),
            })
    }

    /* We are attempting to resolve an inference variable with a type expression. We need to ensure that
    doing so does not make any skolem constants visible at scope levels less than the the level for the skolem
    constant.  */

    fn check_for_skolem_escape(
        &self,
        reachable_from_level: ScopeLevel,
        type_expr: &MetaVarTypeExpr,
    ) -> Result<(), Error> {
        self.pruned_iter_type_expr(type_expr)
            .try_for_each(|mv| match mv {
                MetaVar::Skolem(SkolemConst { level, .. }) => {
                    if reachable_from_level < *level {
                        Err(Error::Unification(UnificationError::SkolemEscape))
                    } else {
                        Ok(())
                    }
                }
                _ => Ok(()),
            })
    }

    /* We are about to resolve an inference variable with a type expression. That will make
    all of the inference variables with the type expression reachable fron the same scope
    level as the variable we are resolving. */

    fn mark_reachable_from_level(&mut self, level: ScopeLevel, type_expr: &MetaVarTypeExpr) {
        for mv in type_expr.iter() {
            if let MetaVar::Inference(inference_id) = mv
                && level < self.inferences[inference_id.id].reachable_from_level
            {
                /* When we lower the reachability value for an inference, we need to
                lower it for all inference variables reachable from that inference. We
                do this first to make sure we never have a case where parents are shown
                as more reachable than their children. */
                if let Some(resolution) = self.inferences[inference_id.id].opt_resolution.clone() {
                    self.mark_reachable_from_level(level, &resolution);
                }
                /* Now we can adjust the parent. */
                self.inferences[inference_id.id].reachable_from_level = level;
            }
        }
    }

    /* Chase down through resolved types. A more sophisticated version
    could update the path or at least a cached path so that we could
    move faster in the future. FIXME */

    fn prune(&mut self, t: MetaVarTypeExpr) -> MetaVarTypeExpr {
        if let TypeExpr::Ext(MetaVar::Inference(inference_id)) = &t {
            match &self.inferences[inference_id.id].opt_resolution {
                Some(res) => self.prune(res.clone()),
                None => t,
            }
        } else {
            t
        }
    }

    /* Compact out all of the resolutions in a type expression so that inference
    variables only appear at the leaves. */

    fn prune_resolved_inferences(&mut self, type_expr: &MetaVarTypeExpr) -> MetaVarTypeExpr {
        type_expr.bind(&mut |mv| match mv {
            MetaVar::Inference(inference_id) => match self.inferences[inference_id.id].opt_resolution.clone() {
                Some(resolution) => self.prune(resolution),
                None => TypeExpr::ext(mv.clone())
            }
            MetaVar::Skolem(_) => TypeExpr::ext(mv.clone())
        })
    }

    /* Iterate a type expression following resolved inference variables as we go
    and reporting type extensions. */

    fn pruned_iter_type_expr<'a>(&'a self, type_expr: &'a MetaVarTypeExpr) -> PrunedIter<'a> {
        PrunedIter {
            ctx: self,
            stack: vec![type_expr],
        }
    }

    /* Split a type instance expression into a parameter and a result type instance.
    If the input type instance is not a function or an unresolved inference variable,
    then we generate an error. */
    fn split_function(
        &mut self,
        fn_type_expr: MetaVarTypeExpr,
    ) -> Result<(MetaVarTypeExpr, MetaVarTypeExpr), Error> {
        let pruned = self.prune(fn_type_expr);
        match pruned {
            // If we have a function, we can just split it.
            TypeExpr::Func(ft) => Ok((ft.param.clone(), ft.result.clone())),
            // If we have an inference variable, it must be unresolved and we
            // build a resolution.
            TypeExpr::Ext(MetaVar::Inference(inference_id)) => {
                let param_type_expr = self.create_inference_variable_type_expr();
                let result_type_expr = self.create_inference_variable_type_expr();
                let func_type_expr =
                    TypeExpr::func(param_type_expr.clone(), result_type_expr.clone());
                self.resolve_inference_variable(inference_id, func_type_expr)?;
                Ok((param_type_expr, result_type_expr))
            }
            // Otherwise, the type is not a function and never will be.
            TypeExpr::Named(_)
            | TypeExpr::Apply(_)
            | TypeExpr::Unit
            | TypeExpr::Tuple(_)
            | TypeExpr::Ext(MetaVar::Skolem(_)) => Err(Error::NotAFunction(pruned)),
        }
    }

    fn split_tuple(
        &mut self,
        tuple_size: usize,
        tuple_type_expr: MetaVarTypeExpr,
    ) -> Result<Rc<[MetaVarTypeExpr]>, Error> {
        let pruned = self.prune(tuple_type_expr);
        match pruned {
            // If we have a tuple, then it either has the right number of elements and we
            // can run with it or it does not and we trigger an error.
            TypeExpr::Tuple(elements) => {
                if elements.len() == tuple_size {
                    Ok(elements)
                } else {
                    Err(Error::TupleSizeMismatch {
                        want: tuple_size,
                        have: elements.len(),
                    })
                }
            }
            // If we prune down to an instance, then it must be unresolved and we will resolve
            // it to a tuple built with fresh inference variables.
            TypeExpr::Ext(MetaVar::Inference(inference_id)) => {
                let elements =
                    std::iter::repeat_with(|| self.create_inference_variable_type_expr())
                        .take(tuple_size)
                        .collect::<Vec<MetaVarTypeExpr>>();
                let elements_rc: Rc<[MetaVarTypeExpr]> = Rc::from(elements);
                let new_tuple_type = TypeExpr::tuple_from_rc(elements_rc.clone());
                self.resolve_inference_variable(inference_id, new_tuple_type)?;
                Ok(elements_rc)
            }
            // Anything else is not a tuple and never will be.
            TypeExpr::Named(_)
            | TypeExpr::Apply(_)
            | TypeExpr::Unit
            | TypeExpr::Func(_)
            | TypeExpr::Ext(MetaVar::Skolem(_)) => Err(Error::NotATuple(pruned)),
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
        E::Local(..) => false,
        E::Global(..) => false,
        E::Unit => false,
    }
}

/* The following iterator is very similar to the iterator for TypeExpr but it is designed to
follow inference resolutions and continue iterating. */
struct PrunedIter<'a> {
    ctx: &'a Context,
    stack: Vec<&'a MetaVarTypeExpr>,
}

impl<'a> std::iter::Iterator for PrunedIter<'a> {
    type Item = &'a MetaVar;

    fn next(&mut self) -> Option<Self::Item> {
        while let Some(top_expr) = self.stack.pop() {
            use TypeExpr as TE;
            match top_expr {
                TE::Ext(x) => {
                    if let MetaVar::Inference(inference_id) = x {
                        match &self.ctx.inferences[inference_id.id].opt_resolution {
                            Some(res) => self.stack.push(res),
                            None => return Some(x),
                        }
                    }
                }
                TE::Unit => (),
                TE::Named(_) => (),
                TE::Func(func_expr) => {
                    self.stack.push(&func_expr.result);
                    self.stack.push(&func_expr.param);
                }
                TE::Apply(apply_expr) => {
                    self.stack.push(&apply_expr.arg);
                    self.stack.push(&apply_expr.constructor);
                }
                TE::Tuple(elements) => {
                    for element in elements.iter().rev() {
                        self.stack.push(element)
                    }
                }
            }
        }

        None
    }
}
