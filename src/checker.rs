/* Type Checker */

use crate::lambda;
use crate::names::{TypeName, TypeVarName, VarName};
use crate::type_expr::TypeExpr;
use lambda::{Expr, TypeDecl, TypeDeclExpr};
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
    VariableNotFound(VarName),
    NoReplacementForTypeVariable(TypeVarName),
}

pub fn check_value_definition(
    name: &VarName,
    opt_type_decl: Option<&TypeDecl>,
    def_expr: &Expr,
) -> Result<TypeDecl, Error> {
    let mut ctx = Context::new();
    match opt_type_decl {
        Some(type_decl) => {
            let lexical_type_decl_expr = ctx.import_lexical_type_decl(type_decl)?;
            let variable_type = if allow_recursion(def_expr) {
                lexical_type_decl_expr.to_variable_type()
            } else {
                VariableType::IllegalRecursion
            };
            ctx.with_var(name, variable_type, |inner_ctx| {
                inner_ctx.with_skolemized_lexical_type_decl_expr(
                    &lexical_type_decl_expr,
                    |innermost_ctx, skolemized_type_expr| {
                        innermost_ctx.check_expr(&skolemized_type_expr, def_expr)
                    },
                )?;
                Ok(type_decl.clone())
            })
        }
        None => {
            let inference_type_instance = ctx.create_inference_type_instance();
            let variable_type = if allow_recursion(def_expr) {
                VariableType::Instance(inference_type_instance.clone())
            } else {
                VariableType::IllegalRecursion
            };
            ctx.with_var(name, variable_type, |inner_ctx| {
                inner_ctx.check_expr(&inference_type_instance, def_expr)?;
                let declared_type = inner_ctx.generalize_type_instance(&inference_type_instance)?;
                Ok(declared_type)
            })
        }
    }
}

/* When we are reasoning about types, we use type instance expressions. These
have no free type variables. They do have instances to be solved for and
skolem constants representing specific but unknown types. */

type TypeInstanceExpr = TypeExpr<MetaVarExtension>;

#[derive(Clone)]
enum MetaVarExtension {
    Inference(InferenceId),
    Skolem(SkolemConst),
}

impl TypeInstanceExpr {
    fn meta_var(mv: MetaVarExtension) -> Self {
        TypeExpr::ext(mv)
    }
}

/* Declarations can also include type variables for variables to be filled in when
checking or instantiating the declaration. */

type LexicalTypeDeclExpr = TypeExpr<LexicalDeclExtension>;

impl LexicalTypeDeclExpr {
    fn type_var(tv_name: &TypeVarName) -> Self {
        LexicalTypeDeclExpr::ext(LexicalDeclExtension::TypeVar(tv_name.clone()))
    }
}

#[derive(Clone)]
enum LexicalDeclExtension {
    TypeVar(TypeVarName),
    MetaVar(MetaVarExtension),
}

/* Inference variables are identified by an index into the inference entry vector in
the context. */

#[derive(Clone)]
struct InferenceId {
    id: usize,
}

/* Skolem constants are made unique by an id counter. We also track the level in the skolem
scope stack at which they are created so that we can detect skolem escapes.  */

#[derive(Clone)]
struct SkolemConst {
    level: u32,
    id: u32,
}

/* We need booleans when checking if/then/else expressions. */

fn bool_type_instance() -> TypeInstanceExpr {
    TypeExpr::named(&TypeName::new("Bool"))
}

/* We provide a way to conver a type decl to a variable type.  */

impl LexicalTypeDeclExpr {
    /* Convert to variable type. */

    fn to_variable_type(&self) -> VariableType {
        match self.without_type_vars() {
            Some(simple_type_expr) => VariableType::Instance(simple_type_expr),
            None => VariableType::LexicalDecl(self.clone()),
        }
    }

    /* See whether we can simply map to a type instance expression without
    any true changes. */

    fn without_type_vars(&self) -> Option<TypeInstanceExpr> {
        if self.has_type_vars() {
            None
        } else {
            self.convert_to_type_instance_expr()
        }
    }

    fn has_type_vars(&self) -> bool {
        self.any(&|e| matches!(e, LexicalDeclExtension::TypeVar(_)))
    }

    fn convert_to_type_instance_expr(&self) -> Option<TypeInstanceExpr> {
        self.map_option(&mut |x| match x {
            LexicalDeclExtension::MetaVar(mv) => Some(mv.clone()),
            LexicalDeclExtension::TypeVar(_) => None,
        })
    }
}

/* Local variable types can be declared in a variety of ways depending on
whether we  are inferring them, have already resolved a type, or they are
signaling an illegal recursion. */

#[derive(Clone)]
enum VariableType {
    Instance(TypeInstanceExpr),
    LexicalDecl(LexicalTypeDeclExpr),
    IllegalRecursion,
}

/* Inference variables lead to inference entries which track the resolution if any
as well as the level from which they can be reached. */

struct InferenceEntry {
    reachable_from_level: u32,
    opt_resolution: Option<TypeInstanceExpr>,
}

struct Context {
    vars: Vec<(VarName, VariableType)>,
    type_vars: Vec<(TypeVarName, MetaVarExtension)>,
    inferences: Vec<InferenceEntry>,
    skolem_level: u32,
    next_skolem_id: u32,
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
    ) -> Option<MetaVarExtension> {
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

    fn create_skolem(&mut self) -> MetaVarExtension {
        let sk = MetaVarExtension::Skolem(SkolemConst {
            level: self.skolem_level,
            id: self.next_skolem_id,
        });
        self.next_skolem_id += 1;
        sk
    }

    /* We can also instantiate type declaration. This will ignore the contents of the type
    variable stack since it is primarily intended for use with references to values from beyond
    the expression being analyzed. */

    fn instantiate_global_type_decl(
        &mut self,
        type_decl: &TypeDecl,
    ) -> Result<TypeInstanceExpr, InternalError> {
        // We implement by converting to the structure of a LexicalTypeDeclExpr and
        // then instantiate that.
        let lexical_type_decl_expr =
            type_decl
                .type_decl_expr
                .map(&mut |lambda::TVar(type_var_name)| {
                    LexicalDeclExtension::TypeVar(type_var_name.clone())
                });
        self.instantiate_lexical_type_decl_expr(&lexical_type_decl_expr)
    }

    /* We can also go the other way. This should only be used at the top level of the logic
    as it assumes all type inference variable binding is complete. It will generate type
    variables for any unresolved inference variables since these can apparently be
    instantiates with any typ4. */

    fn generalize_type_instance(
        &mut self,
        _instance_type: &TypeInstanceExpr,
    ) -> Result<TypeDecl, Error> {
        Err(Error::Internal(InternalError::NotYetImplemented))
    }

    /* We can also convert a lambda::TypeDecl into a LexicalTypeDecl replacing any type
    variables already in scope with their current binding. */

    fn import_lexical_type_decl(&self, type_decl: &TypeDecl) -> Result<LexicalTypeDeclExpr, Error> {
        let local_type_decl_expr: LexicalTypeDeclExpr =
            type_decl
                .type_decl_expr
                .map(&mut |lambda::TVar(type_var_name)| match self
                    .find_type_var_rep(0, type_var_name)
                {
                    Some(instance_extension) => {
                        LexicalDeclExtension::MetaVar(instance_extension.clone())
                    }
                    None => LexicalDeclExtension::TypeVar(type_var_name.clone()),
                });
        Ok(local_type_decl_expr)
    }

    /* Take a local type decl and convert it int a type instance by skolemizing the
    type variables referenced in the type decl and pushing them onto the type variable
    stack. The stack will be cleaned up when we exit. Because the inner function returns
    () if it succeeds, we cannot have any skolem leakage through this function. */

    fn with_skolemized_lexical_type_decl_expr<F>(
        &mut self,
        lexical_type_decl_expr: &LexicalTypeDeclExpr,
        inner: F,
    ) -> Result<(), Error>
    where
        F: FnOnce(&mut Self, TypeInstanceExpr) -> Result<(), Error>,
    {
        // Remember the type vars stack height and skolem scope so we can reset them
        let old_type_vars_height = self.type_vars.len();
        let old_skolem_level = self.skolem_level;
        // Increment the skolem scope level.
        self.skolem_level += 1;
        // Generate a skolemized version of the declared type expression generating new
        // skolems for each type variable we encounter, pushing the new skolems onto the
        // type vars stack, and only generating instances once.
        let skolemized_type_expr: TypeInstanceExpr =
            lexical_type_decl_expr.map(&mut |ex| match ex {
                LexicalDeclExtension::MetaVar(mv) => mv.clone(),
                LexicalDeclExtension::TypeVar(type_var_name) => {
                    let option_rep = self.find_type_var_rep(old_type_vars_height, type_var_name);
                    match option_rep {
                        Some(rep_type_instance) => rep_type_instance.clone(),
                        None => {
                            let sk = self.create_skolem();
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

    fn instantiate_lexical_type_decl_expr(
        &mut self,
        lexical_type_decl_expr: &LexicalTypeDeclExpr,
    ) -> Result<TypeInstanceExpr, InternalError> {
        let mut variable_replacements: Vec<(TypeVarName, MetaVarExtension)> = Vec::new();
        let mapped = lexical_type_decl_expr.map(&mut |ex| match ex {
            LexicalDeclExtension::TypeVar(type_var_name) => {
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
            LexicalDeclExtension::MetaVar(mvar) => mvar.clone(),
        });
        Ok(mapped)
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
            Some(VariableType::LexicalDecl(lexical_type_decl)) => self
                .instantiate_lexical_type_decl_expr(&lexical_type_decl)
                .map_err(Error::Internal),
            Some(VariableType::IllegalRecursion) => Err(Error::IllegalRecursion(var_name.clone())),
        }
    }

    fn instantiate_const(&mut self, type_name: &TypeName) -> TypeInstanceExpr {
        TypeInstanceExpr::named(type_name)
    }

    fn infer_expr(&mut self, expr: &Expr) -> Result<TypeInstanceExpr, Error> {
        use crate::lambda::Expr as E;
        match expr {
            E::Var(var_name) => self.instantiate_var(var_name),
            E::Const(type_name) => Ok(self.instantiate_const(type_name)),
            E::Global(_, type_decl) => self
                .instantiate_global_type_decl(type_decl)
                .map_err(Error::Internal),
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
        let param_type_expr = self.create_inference_type_instance();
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
        self.with_var(var_name, body_var_type, |ctx| {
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
        self.with_var(var_name, body_var_type, |ctx| ctx.infer_expr(body_expr))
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
                let local_type_decl = self.import_lexical_type_decl(type_decl)?;
                let body_var_type = local_type_decl.to_variable_type();
                let def_var_type = if allow_recursion(def_expr) {
                    body_var_type.clone()
                } else {
                    VariableType::IllegalRecursion
                };
                // Process the definition.
                self.with_var(var_name, def_var_type, |ctx| {
                    ctx.with_skolemized_lexical_type_decl_expr(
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
                let inferred_var_type = self.create_inference_type_instance();
                let body_var_type = VariableType::Instance(inferred_var_type.clone());
                let def_var_type = if allow_recursion(def_expr) {
                    body_var_type.clone()
                } else {
                    VariableType::IllegalRecursion
                };
                self.with_var(var_name, def_var_type, |ctx| {
                    ctx.check_expr(&inferred_var_type, def_expr)
                })?;
                Ok(body_var_type)
            }
        }
    }

    fn check_bool(&mut self, expr: &Expr) -> Result<(), Error> {
        self.check_expr(&bool_type_instance(), expr)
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

    fn create_inference_metavar(&mut self) -> MetaVarExtension {
        let inference_id = self.inferences.len();
        self.inferences.push(InferenceEntry {
            reachable_from_level: self.skolem_level,
            opt_resolution: None,
        });
        MetaVarExtension::Inference(InferenceId { id: inference_id })
    }

    fn create_inference_type_instance(&mut self) -> TypeInstanceExpr {
        let inference_metavar = self.create_inference_metavar();
        TypeInstanceExpr::ext(inference_metavar)
    }

    fn resolve_inference_variable(&self, resolution: TypeInstanceExpr) -> Result<(), Error> {
        Err(Error::Internal(InternalError::NotYetImplemented))
    }

    fn prune(&mut self, t: TypeInstanceExpr) -> TypeInstanceExpr {
        // NotYetImplemented
        t
    }

    /* Split a type instance expression into a parameter and a result type instance.
    If the input type instance is not a function or an unresolved inference variable,
    then we generate an error. */
    fn split_function(
        &mut self,
        fn_type_expr: TypeInstanceExpr,
    ) -> Result<(TypeInstanceExpr, TypeInstanceExpr), Error> {
        let pruned = self.prune(fn_type_expr);
        match pruned {
            // If we have a function, we can just split it.
            TypeExpr::Func(ft) => Ok((ft.param.clone(), ft.result.clone())),
            // If we have an inference variable, it must be unresolved and we
            // build a resolution.
            TypeExpr::Ext(MetaVarExtension::Inference(inference_id)) => {
                let param_type_expr = self.create_inference_type_instance();
                let result_type_expr = self.create_inference_type_instance();
                let func_type_expr =
                    TypeExpr::func(param_type_expr.clone(), result_type_expr.clone());
                self.resolve_inference_variable(func_type_expr)?;
                Ok((param_type_expr, result_type_expr))
            }
            // Otherwise, the type is not a function and never will be.
            TypeExpr::Named(_)
            | TypeExpr::Apply(_)
            | TypeExpr::Unit
            | TypeExpr::Tuple(_)
            | TypeExpr::Ext(MetaVarExtension::Skolem(_)) => Err(Error::NotAFunction(pruned)),
        }
    }

    fn split_tuple(
        &mut self,
        tuple_size: usize,
        tuple_type_expr: TypeInstanceExpr,
    ) -> Result<Rc<[TypeInstanceExpr]>, Error> {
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
            TypeExpr::Ext(MetaVarExtension::Inference(inference_id)) => {
                let elements = std::iter::repeat_with(|| self.create_inference_type_instance())
                    .take(tuple_size)
                    .collect::<Vec<TypeInstanceExpr>>();
                let elements_rc: Rc<[TypeInstanceExpr]> = Rc::from(elements);
                let new_tuple_type = TypeExpr::tuple_from_rc(elements_rc.clone());
                self.resolve_inference_variable(new_tuple_type)?;
                Ok(elements_rc)
            }
            // Anything else is not a tuple and never will be.
            TypeExpr::Named(_)
            | TypeExpr::Apply(_)
            | TypeExpr::Unit
            | TypeExpr::Func(_)
            | TypeExpr::Ext(MetaVarExtension::Skolem(_)) => Err(Error::NotATuple(pruned)),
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
