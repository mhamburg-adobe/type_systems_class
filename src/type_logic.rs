use crate::global_type_decl::{GlobalTypeDecl, GlobalTypeDeclExpr};
use crate::names::{TypeName, TypeVarName, ValueName};
use crate::pattern::Pattern;
use crate::type_expr::TypeExpr;
use std::collections::HashMap;

/* Errors reflect problems during unification and similar operations. We also provide a hook for
extending with other errors. This supports nested use of the type logic context. */

#[derive(Debug)]
pub enum Error<E> {
    CyclicResolution,
    SkolemEscape(usize, TypeVarName),
    TupleSizeMismatch(usize, usize),
    TypeNameMismatch(TypeName, TypeName),
    SkolemMismatch(usize, TypeVarName, usize, TypeVarName),
    TypeIsNotAFunction(TypeInstance),
    TypeMismatch(TypeInstance, TypeInstance),
    RepeatedVariableNameInPattern(ValueName),
    TypeDeclarationDoesNotMatchUnitPattern(MetaVarTypeExpr),
    TypeDeclarationDoesNotMatchTuplePattern(MetaVarTypeExpr),
    InternalErrorUnresolvedAlreadyResolved,
    InternalErrorTypeVarsDisallowed,
    Ext(E),
}

// FIXME: Update and revise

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

pub type ScopeDepth = u32;

/* When we are reasoning about types, we use type expressions extended
with inference variables and skolem constants. Inference variables
represent types to be solved for. Skolem constants represent specific
but unknown types. These have no (free) type variables. */

type MetaVarTypeExpr = TypeExpr<MetaVar>;

impl MetaVarTypeExpr {
    /* We can transform a meta type expression replacing free type variables
    with meta variables. Such replacement is optional. */

    fn replace_free_type_vars<F>(&self, gen_replacement: &mut F) -> (Self, Vec<ActiveTypeVarEntry>)
    where
        F: FnMut(&TypeVarName) -> Option<MetaVar>,
    {
        let mut type_var_replacements: Vec<(TypeVarName, Option<MetaVar>)> = Vec::new();
        let new_meta_type_expr =
            self.do_replace_free_type_vars(&mut type_var_replacements, gen_replacement);
        let final_type_var_replacements = type_var_replacements
            .into_iter()
            .filter_map(|(type_var_name, opt_replacement)| {
                opt_replacement
                    .map(|replacement| ActiveTypeVarEntry::new(type_var_name, replacement))
            })
            .collect::<Vec<_>>();
        (new_meta_type_expr, final_type_var_replacements)
    }

    fn do_replace_free_type_vars<F>(
        &self,
        type_var_replacements: &mut Vec<(TypeVarName, Option<MetaVar>)>,
        gen_replacement: &mut F,
    ) -> Self
    where
        F: FnMut(&TypeVarName) -> Option<MetaVar>,
    {
        match self {
            TypeExpr::Unit | TypeExpr::Named(_) | TypeExpr::Ext(_) => self.clone(),
            TypeExpr::TypeVar(type_var_name) => {
                let opt_opt_replacement = type_var_replacements
                    .iter()
                    .find(|(tv_name, _)| tv_name == type_var_name)
                    .map(|(_, replacement)| replacement);
                match opt_opt_replacement {
                    // If we have a replacement metavar, use it.
                    Some(Some(replacement_meta_var)) => TypeExpr::ext(replacement_meta_var.clone()),
                    // If we've preciously tried to replace it and did not get a replacement, stick with the type var.
                    Some(None) => self.clone(),
                    // If we haven't tried to replace it, try to generate a replacement and use it.
                    None => {
                        let opt_meta_var = gen_replacement(type_var_name);
                        type_var_replacements.push((type_var_name.clone(), opt_meta_var.clone()));
                        match opt_meta_var {
                            Some(meta_var) => TypeExpr::ext(meta_var),
                            None => self.clone(),
                        }
                    }
                }
            }
            TypeExpr::Func(func_type_expr) => {
                let param_type_expr = func_type_expr
                    .param
                    .do_replace_free_type_vars(type_var_replacements, gen_replacement);
                let result_type_expr = func_type_expr
                    .result
                    .do_replace_free_type_vars(type_var_replacements, gen_replacement);
                TypeExpr::func(param_type_expr, result_type_expr)
            }
            TypeExpr::Apply(apply_type_expr) => {
                let constructor_type_expr = apply_type_expr
                    .constructor
                    .do_replace_free_type_vars(type_var_replacements, gen_replacement);
                let arg_type_expr = apply_type_expr
                    .arg
                    .do_replace_free_type_vars(type_var_replacements, gen_replacement);
                TypeExpr::apply(constructor_type_expr, arg_type_expr)
            }
            TypeExpr::Tuple(src_elements) => {
                let dst_elements = src_elements
                    .iter()
                    .map(|element| {
                        element.do_replace_free_type_vars(type_var_replacements, gen_replacement)
                    })
                    .collect::<Vec<_>>();
                TypeExpr::tuple(dst_elements)
            }
        }
    }
}

/* A type instance is a meta type expression without free type variables.
If one does leave type variables free, then this will cause unification
to error out. */

#[derive(Clone)]
pub struct TypeInstance {
    t: MetaVarTypeExpr,
}

impl TypeInstance {
    pub fn via_free_type_var_replacement<F>(
        type_expr: &MetaVarTypeExpr,
        gen_replacement: &mut F,
    ) -> (Self, Vec<ActiveTypeVarEntry>)
    where
        F: FnMut(&TypeVarName) -> MetaVar,
    {
        let (final_type_expr, var_replacements) =
            type_expr.replace_free_type_vars(&mut |tv_name| Some(gen_replacement(tv_name)));
        (Self { t: final_type_expr }, var_replacements)
    }
    pub fn new(t: TypeExpr<MetaVar>) -> Self {
        Self { t }
    }

    pub fn meta_var(mv: MetaVar) -> Self {
        Self {
            t: TypeExpr::ext(mv),
        }
    }

    pub fn named(type_name: &TypeName) -> Self {
        Self::new(TypeExpr::named(type_name))
    }

    pub fn unit() -> Self {
        Self {
            t: TypeExpr::unit(),
        }
    }

    /* We have no free type variables in the parameter and the result, so we have
    no free type variables in their combination. */

    pub fn func(param_type_expr: Self, result_type_expr: Self) -> Self {
        Self {
            t: TypeExpr::func(param_type_expr.t, result_type_expr.t),
        }
    }

    /* Similarly for tuples. */
    pub fn tuple(elements: &[Self]) -> Self {
        let new_elements = elements
            .iter()
            .map(|element| element.t.clone())
            .collect::<Vec<_>>();
        Self {
            t: TypeExpr::tuple(new_elements),
        }
    }
}

impl std::fmt::Display for TypeInstance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> Result<(), std::fmt::Error> {
        write!(f, "{}", self.t)
    }
}

impl std::fmt::Debug for TypeInstance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> Result<(), std::fmt::Error> {
        write!(f, "{:#?}", self.t)
    }
}

#[derive(Clone)]
pub enum MetaVar {
    Inference(InferenceId),
    Skolem(SkolemId),
}

impl std::fmt::Display for MetaVar {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> Result<(), std::fmt::Error> {
        match self {
            Self::Inference(inference_id) => write!(f, "?{}", inference_id.id),
            Self::Skolem(skolem_id) => write!(f, "sk_{}", skolem_id.id),
        }
    }
}

impl std::fmt::Debug for MetaVar {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> Result<(), std::fmt::Error> {
        match self {
            Self::Inference(inference_id) => write!(f, "?{}", inference_id.id),
            Self::Skolem(skolem_id) => write!(f, "sk_{}", skolem_id.id),
        }
    }
}

/* Inference variables are identified by an index into the inference entry vector in
the context. */

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InferenceId {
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

/* Skolem constants are stored in an array of entries and addressed by index.
We also track the level in the skolem scope stack at which they are created so
that we can detect skolem escapes.  */

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkolemId {
    id: usize,
}

struct SkolemEntry {
    depth: ScopeDepth,
    type_var_name: TypeVarName,
}

/* We store the information about inference variables in an array inference entries in the context. */
struct InferenceEntry {
    reachable_from_depth: ScopeDepth,
    opt_resolution: Option<TypeInstance>,
}

/* We use a non-cloneable/copyable type to linearize inference resolution. */

pub struct UnresolvedInference {
    inference_id: InferenceId,
}

impl UnresolvedInference {
    pub fn convert_to_inference_variable_type_instance(self) -> TypeInstance {
        TypeInstance::meta_var(MetaVar::Inference(self.inference_id))
    }
}

/* Type declarations look just like type instances. The difference is that a type
declaration can have free type variables and a type instance should not. */

#[derive(Clone)]
pub struct TypeDecl {
    type_expr: MetaVarTypeExpr,
}

impl TypeDecl {
    pub fn new(type_expr: MetaVarTypeExpr) -> Self {
        Self { type_expr }
    }
}

impl std::fmt::Display for TypeDecl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> Result<(), std::fmt::Error> {
        write!(f, "{}", self.type_expr)
    }
}

impl std::fmt::Debug for TypeDecl {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> Result<(), std::fmt::Error> {
        write!(f, "{:#?}", self.type_expr)
    }
}

/* To support lexical type scoping, we employ a stack of active type vars.
This module does not actually maintain the stack. It just reports back
entries that could be added when skolemizing types and uses the stack
when importing global type declarations as lexical type declarations.
This structure is opaque to the client. */

#[derive(Clone)]
pub struct ActiveTypeVarEntry {
    type_var_name: TypeVarName,
    meta_var: MetaVar,
}

impl ActiveTypeVarEntry {
    fn new(type_var_name: TypeVarName, meta_var: MetaVar) -> Self {
        ActiveTypeVarEntry {
            type_var_name,
            meta_var,
        }
    }
}

/* We wrap want types so that we can apply special treatment.  Note that this
does not implement clone.  */

pub struct WantTypeInstance {
    t: TypeInstance,
}

/* We can extract the underlying TypeInstance back out of a WantTypeInstance.
Doing so consumes the WantTypeInstance. */

// FIXME: Maybe we should make this go away?

impl WantTypeInstance {
    pub fn convert_to_type_instance(self) -> TypeInstance {
        self.t
    }

    pub fn unit() -> Self {
        Self {
            t: TypeInstance::unit(),
        }
    }

    fn meta_var(mv: MetaVar) -> Self {
        Self {
            t: TypeInstance::meta_var(mv),
        }
    }
}

/* We similarly wrap have type instances so that we can force further
constraints on them.  */

pub struct HaveTypeInstance {
    t: TypeInstance,
}

impl HaveTypeInstance {
    pub fn convert_to_type_instance(self) -> TypeInstance {
        self.t
    }

    pub fn func(param_type_instance: TypeInstance, result_have_type_instance: Self) -> Self {
        /* The parameter of a functional have type instance can be anything. The result must be a have type instance. */
        HaveTypeInstance {
            t: TypeInstance::func(param_type_instance, result_have_type_instance.t),
        }
    }

    pub fn tuple(elements: Vec<Self>) -> Self {
        let elements_type_instances = elements
            .into_iter()
            .map(|have_element| have_element.t)
            .collect::<Vec<_>>();
        Self {
            t: TypeInstance::tuple(&elements_type_instances),
        }
    }

    pub fn meta_var(mv: MetaVar) -> Self {
        Self {
            t: TypeInstance::meta_var(mv),
        }
    }
}

pub struct Context {
    current_scope_depth: ScopeDepth,
    inferences: Vec<InferenceEntry>,
    skolems: Vec<SkolemEntry>,
    active_type_vars: Vec<ActiveTypeVarEntry>,
}

impl Context {
    pub fn new() -> Self {
        Self {
            current_scope_depth: 0,
            skolems: Vec::new(),
            inferences: Vec::with_capacity(16),
            active_type_vars: Vec::with_capacity(8),
        }
    }
}

/* Scope depth: Note that when we nest scope, we disallow passing information back out. It has
to pass through the inference variables. */

impl Context {
    fn with_nested_scope<E, F>(&mut self, inner: F) -> Result<(), E>
    where
        F: FnOnce(&mut Self) -> Result<(), E>,
    {
        let old_scope_depth = self.current_scope_depth;
        self.current_scope_depth += 1;
        let r = inner(self);
        self.current_scope_depth = old_scope_depth;
        r
    }
}

/* Skolems */

impl Context {
    fn create_skolem_meta_var(&mut self, type_var_name: TypeVarName) -> MetaVar {
        let skolem_id = SkolemId {
            id: self.skolems.len(),
        };

        self.skolems.push(SkolemEntry {
            depth: self.current_scope_depth,
            type_var_name,
        });

        MetaVar::Skolem(skolem_id)
    }
}

/* When we resolve an inference, we can succeed, we can fail because the resolution fails,
or we can fail because the target inference is already resolved. The last case would represent
a type system failure for UnresolvedInferences because the whole point of unresolved inferences
is that they get eaten when we resolve the inference or when we turn them into meta variable
type instances which would be eligible for unification. On the other hand, for unification,
this last case just means that we should unify more deeply. */

enum ResolutionResult<E> {
    Success,
    BadResolution(Error<E>),
    AlreadyResolved(TypeInstance),
}

/* Inference variables */

impl Context {
    fn create_inference_id(&mut self) -> InferenceId {
        let inference_id = InferenceId {
            id: self.inferences.len(),
        };
        self.inferences.push(InferenceEntry {
            reachable_from_depth: self.current_scope_depth,
            opt_resolution: None,
        });
        inference_id
    }

    pub fn create_inference_variable_meta_var(&mut self) -> MetaVar {
        MetaVar::Inference(self.create_inference_id())
    }

    pub fn create_inference_variable_type_instance(&mut self) -> TypeInstance {
        TypeInstance::meta_var(self.create_inference_variable_meta_var())
    }

    fn get_opt_resolution(&self, inference_id: InferenceId) -> Option<TypeInstance> {
        self.inferences[inference_id.id].opt_resolution.clone()
    }

    fn get_reachable_from_depth(&self, inference_id: InferenceId) -> ScopeDepth {
        self.inferences[inference_id.id].reachable_from_depth
    }

    pub fn with_unresolved_inference<E, F>(&mut self, inner: F) -> Result<HaveTypeInstance, E>
    where
        F: FnOnce(&mut Self, UnresolvedInference) -> Result<(), E>,
    {
        let inference_id = self.create_inference_id();
        inner(self, UnresolvedInference { inference_id })?;
        // Do a little pruning in case this inference existed only to be resolved.
        match self.get_opt_resolution(inference_id) {
            Some(resolution) => Ok(self.convert_to_have_type_instance(resolution)),
            None => Ok(HaveTypeInstance::meta_var(MetaVar::Inference(inference_id))),
        }
    }

    pub fn resolve_unresolved_inference<E>(
        &mut self,
        unresolved_inference: UnresolvedInference,
        proposed_resolution: HaveTypeInstance,
    ) -> Result<(), Error<E>> {
        match self.try_resolve_inference(unresolved_inference.inference_id, &proposed_resolution.t)
        {
            ResolutionResult::Success => Ok(()),
            ResolutionResult::BadResolution(error) => Err(error),
            ResolutionResult::AlreadyResolved(_) => {
                Err(Error::InternalErrorUnresolvedAlreadyResolved)
            }
        }
    }

    /* Try to resolve an inference. */

    fn try_resolve_inference<E>(
        &mut self,
        target_inference_id: InferenceId,
        proposed_resolution: &TypeInstance,
    ) -> ResolutionResult<E> {
        // Exit fast if the target is already resolved.

        if let Some(existing_resolution) = self.get_opt_resolution(target_inference_id) {
            return ResolutionResult::AlreadyResolved(existing_resolution.clone());
        }

        // Handle resolution with another inference specially.

        if let TypeExpr::Ext(MetaVar::Inference(resolution_inference_id_ref)) =
            &proposed_resolution.t
        {
            let resolution_inference_id = *resolution_inference_id_ref;

            // Matching id's succeed automatically.
            if target_inference_id == resolution_inference_id {
                return ResolutionResult::Success;
            }

            // If the proposed resolution inference is already resolved, then use that instead.
            if let Some(resolution_resolution) = self.get_opt_resolution(resolution_inference_id) {
                return self.try_resolve_inference(target_inference_id, &resolution_resolution);
            }

            // If the target inference has a lower reachability depth than the proposed resolution,
            // we flip them so that we do not make other depth changes.
            if self.get_reachable_from_depth(target_inference_id)
                < self.get_reachable_from_depth(resolution_inference_id)
            {
                return self.try_resolve_inference(
                    resolution_inference_id,
                    &TypeInstance::meta_var(MetaVar::Inference(target_inference_id)),
                );
            }

            // Otherwise we fall through...
        }

        // Check for cyclic errors and skolem exposure.

        let target_reachable_from_depth = self.get_reachable_from_depth(target_inference_id);

        for mv in self.pruned_iter_type_instance(proposed_resolution) {
            match mv {
                MetaVar::Inference(leaf_inference_id) => {
                    if *leaf_inference_id == target_inference_id {
                        return ResolutionResult::BadResolution(Error::CyclicResolution);
                    }
                }
                MetaVar::Skolem(leaf_skolem_id) => {
                    if target_reachable_from_depth < self.skolems[leaf_skolem_id.id].depth {
                        return ResolutionResult::BadResolution(Error::SkolemEscape(
                            leaf_skolem_id.id,
                            self.skolems[leaf_skolem_id.id].type_var_name.clone(),
                        ));
                    }
                }
            }
        }

        // Reduce reachability for the proposed resolution.

        self.reduce_reachable_from_depth_for_type_instance(
            target_reachable_from_depth,
            &proposed_resolution.t,
        );

        // We should not have mutated the target inference entry, but the reduce
        // reachability call has changed other fields, so we check again.
        // FIXME: Multiple vectors so that we can choose not to change the
        // resolutions?

        match self.get_opt_resolution(target_inference_id) {
            Some(existing_resolution) => ResolutionResult::AlreadyResolved(existing_resolution),
            None => {
                self.inferences[target_inference_id.id].opt_resolution =
                    Some(proposed_resolution.clone());
                ResolutionResult::Success
            }
        }
    }

    fn reduce_reachable_from_depth_for_type_instance(
        &mut self,
        new_depth: ScopeDepth,
        type_instance_expr: &MetaVarTypeExpr,
    ) {
        type_instance_expr
            .iter_extensions()
            .for_each(|mv| match mv {
                MetaVar::Inference(inference_id_ref) => {
                    let inference_id = *inference_id_ref;
                    if new_depth < self.get_reachable_from_depth(inference_id) {
                        if let Some(resolution) = self.get_opt_resolution(inference_id) {
                            self.reduce_reachable_from_depth_for_type_instance(
                                new_depth,
                                &resolution.t,
                            )
                        }
                        self.inferences[inference_id.id].reachable_from_depth = new_depth;
                    }
                }
                MetaVar::Skolem(_) => (),
            })
    }

    /* Compact out all of the resolutions in a type expression so that inference
    variables only appear at the leaves. We start with a type instance and each
    replacement is a type instance, so we end with a type instance. */

    fn prune_resolved_inferences(&mut self, type_instance: TypeInstance) -> TypeInstance {
        TypeInstance {
            t: type_instance.t.bind(&mut |mv| match mv {
                MetaVar::Inference(inference_id) => {
                    match self.inferences[inference_id.id].opt_resolution.clone() {
                        Some(resolution) => self.prune_resolved_inferences(resolution).t,
                        None => TypeExpr::ext(mv.clone()),
                    }
                }
                MetaVar::Skolem(_) => TypeExpr::ext(mv.clone()),
            }),
        }
    }
}

/* Iterate a type expression following resolved inference variables as we go
and reporting type extensions. */

impl Context {
    fn pruned_iter_type_instance<'a>(&'a self, type_instance: &'a TypeInstance) -> PrunedIter<'a> {
        PrunedIter {
            ctx: self,
            stack: vec![&type_instance.t],
        }
    }
}

struct PrunedIter<'a> {
    ctx: &'a Context,
    stack: Vec<&'a MetaVarTypeExpr>,
}

impl<'a> std::iter::Iterator for PrunedIter<'a> {
    type Item = &'a MetaVar;

    fn next(&mut self) -> Option<Self::Item> {
        while let Some(top_instance) = self.stack.pop() {
            match top_instance {
                MetaVarTypeExpr::Ext(mv) => match mv {
                    MetaVar::Inference(inference_id) => {
                        match &self.ctx.inferences[inference_id.id].opt_resolution {
                            Some(res) => self.stack.push(&res.t),
                            None => return Some(mv),
                        }
                    }
                    MetaVar::Skolem(_) => return Some(mv),
                },
                MetaVarTypeExpr::Unit => (),
                MetaVarTypeExpr::Named(_) => (),
                MetaVarTypeExpr::TypeVar(_) => (),
                MetaVarTypeExpr::Func(func_expr) => {
                    self.stack.push(&func_expr.result);
                    self.stack.push(&func_expr.param);
                }
                MetaVarTypeExpr::Apply(apply_expr) => {
                    self.stack.push(&apply_expr.arg);
                    self.stack.push(&apply_expr.constructor);
                }
                MetaVarTypeExpr::Tuple(elements) => {
                    for element in elements.iter().rev() {
                        self.stack.push(element)
                    }
                }
            }
        }

        None
    }
}

/* Unification */

impl Context {
    fn unify<E>(
        &mut self,
        type_instance_a: &TypeInstance,
        type_instance_b: &TypeInstance,
    ) -> Result<(), Error<E>> {
        self.unify_instance_expr(&type_instance_a.t, &type_instance_b.t)
    }

    fn unify_instance_expr<E>(
        &mut self,
        instance_expr_a: &MetaVarTypeExpr,
        instance_expr_b: &MetaVarTypeExpr,
    ) -> Result<(), Error<E>> {
        match (instance_expr_a, instance_expr_b) {
            (MetaVarTypeExpr::TypeVar(_), _) | (_, MetaVarTypeExpr::TypeVar(_)) => {
                Err(Error::InternalErrorTypeVarsDisallowed)
            }
            (MetaVarTypeExpr::Ext(MetaVar::Inference(inference_id_a)), _) => {
                match self.try_resolve_inference(
                    *inference_id_a,
                    &TypeInstance {
                        t: instance_expr_b.clone(),
                    },
                ) {
                    ResolutionResult::Success => Ok(()),
                    ResolutionResult::AlreadyResolved(existing_resolution) => {
                        self.unify_instance_expr(&existing_resolution.t, instance_expr_b)
                    }
                    ResolutionResult::BadResolution(error) => Err(error),
                }
            }
            (_, MetaVarTypeExpr::Ext(MetaVar::Inference(_))) => {
                /* Unify is symmetric, so we just swap the roles of a and b and recurse to hit the
                first branch case.  */
                self.unify_instance_expr(instance_expr_b, instance_expr_a)
            }
            (MetaVarTypeExpr::Unit, MetaVarTypeExpr::Unit) => Ok(()),
            (MetaVarTypeExpr::Func(fn_type_expr_a), MetaVarTypeExpr::Func(fn_type_expr_b)) => {
                self.unify_instance_expr(&fn_type_expr_a.param, &fn_type_expr_b.param)?;
                self.unify_instance_expr(&fn_type_expr_a.result, &fn_type_expr_b.result)
            }
            (MetaVarTypeExpr::Apply(apply_type_expr_a), MetaVarTypeExpr::Apply(apply_type_expr_b)) => {
                self.unify_instance_expr(
                    &apply_type_expr_a.constructor,
                    &apply_type_expr_b.constructor,
                )?;
                self.unify_instance_expr(&apply_type_expr_a.arg, &apply_type_expr_b.arg)
            }
            (MetaVarTypeExpr::Tuple(elements_a), MetaVarTypeExpr::Tuple(elements_b)) => {
                let len_a = elements_a.len();
                let len_b = elements_b.len();
                if len_a == len_b {
                    for idx in 0..len_a {
                        self.unify_instance_expr(&elements_a[idx], &elements_b[idx])?
                    }
                    Ok(())
                } else {
                    Err(Error::TupleSizeMismatch(len_a, len_b))
                }
            }
            (MetaVarTypeExpr::Named(type_name_a), MetaVarTypeExpr::Named(type_name_b)) => {
                if type_name_a == type_name_b {
                    Ok(())
                } else {
                    Err(Error::TypeNameMismatch(
                        type_name_a.clone(),
                        type_name_b.clone(),
                    ))
                }
            }
            (
                MetaVarTypeExpr::Ext(MetaVar::Skolem(skolem_id_a)),
                MetaVarTypeExpr::Ext(MetaVar::Skolem(skolem_id_b)),
            ) => {
                if skolem_id_a == skolem_id_b {
                    Ok(())
                } else {
                    Err(Error::SkolemMismatch(
                        skolem_id_a.id,
                        self.skolems[skolem_id_a.id].type_var_name.clone(),
                        skolem_id_b.id,
                        self.skolems[skolem_id_b.id].type_var_name.clone(),
                    ))
                }
            }
            (MetaVarTypeExpr::Ext(MetaVar::Skolem(_)), _)
            | (MetaVarTypeExpr::Named(_), _)
            | (MetaVarTypeExpr::Func(_), _)
            | (MetaVarTypeExpr::Apply(_), _)
            | (MetaVarTypeExpr::Tuple(_), _)
            | (MetaVarTypeExpr::Unit, _) => Err(Error::TypeMismatch(
                TypeInstance::new(instance_expr_a.clone()),
                TypeInstance::new(instance_expr_b.clone()),
            )),
        }
    }
}

/* Generalization */

impl Context {
    pub fn generalize_type_instance(
        &mut self,
        have_type_instance: HaveTypeInstance,
    ) -> GlobalTypeDecl {
        let pruned = self.prune_resolved_inferences(have_type_instance.t);
        let mut synthetic_variables: HashMap<InferenceId, GlobalTypeDeclExpr> = HashMap::new();
        let mut synthetic_counter = 0;
        let type_decl_expr = pruned.t.bind(&mut |mv| match &mv {
            MetaVar::Inference(inference_id) => {
                if let Some(existing_synthetic) = synthetic_variables.get(inference_id) {
                    existing_synthetic.clone()
                } else {
                    synthetic_counter += 1;
                    let synthetic_name = TypeVarName::new(&format!("_{}", synthetic_counter));
                    let decl_expr = GlobalTypeDeclExpr::type_var(synthetic_name);
                    synthetic_variables.insert(*inference_id, decl_expr.clone());
                    decl_expr
                }
            }
            MetaVar::Skolem(skolem_id) => {
                let type_var_name_text = &self.skolems[skolem_id.id].type_var_name.get_text();
                let sk_type_var_name =
                    TypeVarName::new(&format!("_sk_{}_{}", skolem_id.id, type_var_name_text));
                GlobalTypeDeclExpr::type_var(sk_type_var_name)
            }
        });
        GlobalTypeDecl::new(type_decl_expr)
    }
}

/* Active type variables. All changes are driven from the checker logic but we maintain
a stack of active type variables to support converting global type declarations to
lexically scoped type declarations by only treating the free type variables that are
not on the active type vars stack as free and replacing those that are on the stack with
their replacement value. */

impl Context {
    pub fn with_active_type_vars<R, F>(
        &mut self,
        new_active_type_vars: Vec<ActiveTypeVarEntry>,
        inner: F,
    ) -> R
    where
        F: FnOnce(&mut Self) -> R,
    {
        let old_active_type_vars_height = self.active_type_vars.len();
        for entry in new_active_type_vars {
            self.active_type_vars.push(entry.clone());
        }
        let r = inner(self);
        self.active_type_vars.truncate(old_active_type_vars_height);
        r
    }

    /* We will search the stack using a linear search. This should not be expensive since there
    are generally few type variables in play. */

    fn find_active_type_var_replacement(&self, type_var_name: &TypeVarName) -> Option<MetaVar> {
        self.active_type_vars
            .iter()
            .rev()
            .find(|entry| entry.type_var_name == *type_var_name)
            .map(|entry| entry.meta_var.clone())
    }
}

/* WantTypeInstance construction */

impl Context {
    pub fn with_want_type_instance<E, F>(
        &mut self,
        type_instance: TypeInstance,
        inner: F,
    ) -> Result<(), Error<E>>
    where
        F: FnOnce(&mut Self, WantTypeInstance) -> Result<(), Error<E>>,
    {
        inner(self, WantTypeInstance { t: type_instance })
    }
}

/* HaveTypeInstance construction */

impl Context {
    pub fn convert_to_have_type_instance(
        &mut self,
        type_instance: TypeInstance,
    ) -> HaveTypeInstance {
        HaveTypeInstance { t: type_instance }
    }
}

/* Type checking */

impl Context {
    pub fn check_want_have<E>(
        &mut self,
        want_type_instance: WantTypeInstance,
        have_type_instance: HaveTypeInstance,
    ) -> Result<(), Error<E>> {
        // Without higher-rank types, this just becomes unify
        self.unify(&want_type_instance.t, &have_type_instance.t)
    }
}

/* Type splitting: FIXME: These could be smarter about the happy case and generate better errors
about the unhappy case. */

impl Context {
    /* Split a want type instance into a paramter and a result want type instance.
    Further split the parameter type instance into a set of variable bindings. */

    pub fn with_split_want_function_over_param_pattern<E, F>(
        &mut self,
        fn_want_type_instance: WantTypeInstance,
        param_pat: &Pattern,
        inner: F,
    ) -> Result<(), Error<E>>
    where
        F: FnOnce(
            &mut Self,
            Vec<(ValueName, TypeInstance)>,
            WantTypeInstance,
        ) -> Result<(), Error<E>>,
    {
        self.split_function_over_param_pattern(&fn_want_type_instance.t, param_pat, inner)
    }

    pub fn split_function_over_param_pattern<E, F>(
        &mut self,
        fn_type_instance: &TypeInstance,
        param_pat: &Pattern,
        inner: F,
    ) -> Result<(), Error<E>>
    where
        F: FnOnce(
            &mut Self,
            Vec<(ValueName, TypeInstance)>,
            WantTypeInstance,
        ) -> Result<(), Error<E>>,
    {
        match &fn_type_instance.t {
            TypeExpr::Ext(MetaVar::Inference(inference_id)) => {
                match self.inferences[inference_id.id].opt_resolution.clone() {
                    Some(resolution) => {
                        self.split_function_over_param_pattern(&resolution, param_pat, inner)
                    }
                    None => {
                        let result_mv = self.create_inference_variable_meta_var();
                        let (param_type_instance, param_bindings) =
                            self.infer_pattern_type_instance_and_bindings(param_pat)?;
                        let fn_type_instance = TypeInstance::func(
                            param_type_instance,
                            TypeInstance::meta_var(result_mv.clone()),
                        );
                        match self.try_resolve_inference(*inference_id, &fn_type_instance) {
                            ResolutionResult::AlreadyResolved(resolution) => self
                                .split_function_over_param_pattern(&resolution, param_pat, inner),
                            ResolutionResult::Success => {
                                inner(self, param_bindings, WantTypeInstance::meta_var(result_mv))
                            }
                            ResolutionResult::BadResolution(error) => Err(error),
                        }
                    }
                }
            }
            TypeExpr::Func(func_type_expr) => {
                // FIXME: THe type instance construction should be fine -- the outer type instance has no free variables, so
                // absent quantification, the inner one should not have them either
                let param_bindings = self.split_type_instance_over_param_pattern(
                    &TypeInstance {
                        t: func_type_expr.param.clone(),
                    },
                    param_pat,
                )?;
                self.with_want_type_instance(
                    TypeInstance {
                        t: func_type_expr.result.clone(),
                    },
                    |inner_ctx, result_want_type_instance| {
                        inner(inner_ctx, param_bindings, result_want_type_instance)
                    },
                )
            }
            TypeExpr::Unit
            | TypeExpr::Apply(_)
            | TypeExpr::TypeVar(_)
            | TypeExpr::Tuple(_)
            | TypeExpr::Named(_)
            | TypeExpr::Ext(MetaVar::Skolem(_)) => {
                Err(Error::TypeIsNotAFunction(fn_type_instance.clone()))
            }
        }
    }

    fn split_type_instance_over_param_pattern<E>(
        &mut self,
        type_instance: &TypeInstance,
        pattern: &Pattern,
    ) -> Result<Vec<(ValueName, TypeInstance)>, Error<E>> {
        // FIXME: This should probably have a pattern directed implementation
        let (param_type_instance, param_bindings) =
            self.infer_pattern_type_instance_and_bindings(pattern)?;
        self.unify(&param_type_instance, type_instance)?;
        Ok(param_bindings)
    }

    pub fn with_split_want_tuple<E, F>(
        &mut self,
        tuple_size: usize,
        tuple_want_type_instance: WantTypeInstance,
        inner: F,
    ) -> Result<(), Error<E>>
    where
        F: FnOnce(&mut Self, Vec<TypeInstance>) -> Result<(), Error<E>>,
    {
        let elements = std::iter::repeat_with(|| self.create_inference_variable_type_instance())
            .take(tuple_size)
            .collect::<Vec<TypeInstance>>();
        let new_tuple_type_instance = TypeInstance::tuple(&elements);
        self.unify(&tuple_want_type_instance.t, &new_tuple_type_instance)?;
        inner(self, elements)
    }
}

/* Type instances for constants and primitives */

impl Context {
    /* Constants are simply defined by type names for now. */
    pub fn instantiate_const(&mut self, type_name: &TypeName) -> TypeInstance {
        TypeInstance::named(type_name)
    }

    /* We need booleans when checking if/then/else expressions. */
    pub fn bool_type_instance(&mut self) -> TypeInstance {
        self.instantiate_const(&TypeName::new("Bool"))
    }

    /* We need unit because we want it to be independent of the empty tuple. */
    pub fn unit_type_instance(&mut self) -> TypeInstance {
        TypeInstance::unit()
    }
}

/* TypeDecl instantiation and skolemization. Skolemization also creates a nested
scope and so operates via callbacks. */

impl Context {
    pub fn instantiate_type_decl(&mut self, type_decl: &TypeDecl) -> HaveTypeInstance {
        let (type_instance, _) =
            TypeInstance::via_free_type_var_replacement(&type_decl.type_expr, &mut |_| {
                self.create_inference_variable_meta_var()
            });
        self.convert_to_have_type_instance(type_instance)
    }

    fn skolemize_type_decl(
        &mut self,
        type_decl: &TypeDecl,
    ) -> (TypeInstance, Vec<ActiveTypeVarEntry>) {
        TypeInstance::via_free_type_var_replacement(&type_decl.type_expr, &mut |type_var_name| {
            self.create_skolem_meta_var(type_var_name.clone())
        })
    }

    pub fn with_type_decl_as_want_type_instance<E, F>(
        &mut self,
        type_decl: &TypeDecl,
        inner: F,
    ) -> Result<(), Error<E>>
    where
        F: FnOnce(&mut Self, Vec<ActiveTypeVarEntry>, WantTypeInstance) -> Result<(), Error<E>>,
    {
        self.with_nested_scope(|inner_ctx| {
            let (skolemized_type_instance, variable_replacements) =
                inner_ctx.skolemize_type_decl(type_decl);
            inner_ctx.with_want_type_instance(
                skolemized_type_instance,
                |inner_ctx2, want_type_instance| {
                    inner(inner_ctx2, variable_replacements, want_type_instance)
                },
            )
        })
    }
}

/* Global Type Decl support. Basically equivalent to the above. */

impl Context {
    fn convert_global_type_decl_to_type_decl(global_type_decl: &GlobalTypeDecl) -> TypeDecl {
        let type_decl_expr: MetaVarTypeExpr = global_type_decl.to_type_expr();
        TypeDecl::new(type_decl_expr)
    }

    pub fn instantiate_global_type_decl(
        &mut self,
        global_type_decl: &GlobalTypeDecl,
    ) -> HaveTypeInstance {
        let type_decl = Self::convert_global_type_decl_to_type_decl(global_type_decl);
        self.instantiate_type_decl(&type_decl)
    }

    /* We can also import a GlobalTypeDecl as a lexical TypeDecl using a stack
    of active type variables to bind as many free type variables as possible. */

    pub fn import_global_type_decl_as_lexical_type_decl(
        &self,
        global_type_decl: &GlobalTypeDecl,
    ) -> TypeDecl {
        let (lexical_type_decl_expr, _) =
            global_type_decl
                .to_type_expr()
                .replace_free_type_vars(&mut |type_var_name| {
                    self.find_active_type_var_replacement(type_var_name)
                });
        TypeDecl::new(lexical_type_decl_expr)
    }
}

/* Pattern support */

impl Context {
    /* Split a type declaration over a pattern returning a mapping from pattern variable names
    to type declarations. */

    pub fn split_type_decl_over_pattern<E>(
        &mut self,
        type_decl: &TypeDecl,
        pattern: &Pattern,
    ) -> Result<Vec<(crate::names::ValueName, TypeDecl)>, Error<E>> {
        let mut variable_decls = Vec::with_capacity(pattern.iter_vars().count());
        self.do_split_type_decl_expr_over_pattern(
            &mut variable_decls,
            &type_decl.type_expr,
            pattern,
        )?;
        Ok(variable_decls)
    }

    fn do_split_type_decl_expr_over_pattern<E>(
        &mut self,
        variable_decls: &mut Vec<(crate::names::ValueName, TypeDecl)>,
        type_decl_expr: &MetaVarTypeExpr,
        pattern: &Pattern,
    ) -> Result<(), Error<E>> {
        use Pattern as P;
        match pattern {
            P::Blank(_) => Ok(()),
            P::Var(var_name) => {
                if variable_decls
                    .iter()
                    .find(|(bound_name, _)| bound_name == var_name)
                    .is_some()
                {
                    Err(Error::RepeatedVariableNameInPattern(var_name.clone()))
                } else {
                    variable_decls.push((var_name.clone(), TypeDecl::new(type_decl_expr.clone())));
                    Ok(())
                }
            }
            P::Unit => match type_decl_expr {
                // FIXME: Could we not extend metavariables here to match the desired target?
                MetaVarTypeExpr::Unit => Ok(()),
                MetaVarTypeExpr::Apply(_)
                | MetaVarTypeExpr::Func(_)
                | MetaVarTypeExpr::Ext(_)
                | MetaVarTypeExpr::Named(_)
                | MetaVarTypeExpr::TypeVar(_)
                | MetaVarTypeExpr::Tuple(_) => Err(Error::TypeDeclarationDoesNotMatchUnitPattern(
                    type_decl_expr.clone(),
                )),
            },
            P::Tuple(pattern_elements) => {
                let type_decl_expr_elements =
                    self.split_type_decl_expr_tuple(pattern_elements.len(), type_decl_expr)?;
                pattern_elements
                    .iter()
                    .zip(type_decl_expr_elements.iter())
                    .try_for_each(|(pattern_element, type_decl_expr_element)| {
                        self.do_split_type_decl_expr_over_pattern(
                            variable_decls,
                            type_decl_expr_element,
                            pattern_element,
                        )
                    })
            }
        }
    }

    fn split_type_decl_expr_tuple<E>(
        &mut self,
        count: usize,
        type_decl_expr: &MetaVarTypeExpr,
    ) -> Result<Vec<MetaVarTypeExpr>, Error<E>> {
        match type_decl_expr {
            MetaVarTypeExpr::Unit
            | MetaVarTypeExpr::Named(_)
            | MetaVarTypeExpr::Apply(_)
            | MetaVarTypeExpr::Func(_)
            | MetaVarTypeExpr::TypeVar(_)
            | MetaVarTypeExpr::Ext(MetaVar::Skolem(_)) => Err(
                Error::TypeDeclarationDoesNotMatchTuplePattern(type_decl_expr.clone()),
            ),
            // FIXME: Split the tuple or recurse on the resolution
            MetaVarTypeExpr::Ext(MetaVar::Inference(_)) => Err(
                Error::TypeDeclarationDoesNotMatchTuplePattern(type_decl_expr.clone()),
            ),
            MetaVarTypeExpr::Tuple(elements) => {
                if elements.len() == count {
                    Ok(elements.to_vec())
                } else {
                    Err(Error::TupleSizeMismatch(count, elements.len()))
                }
            }
        }
    }

    /* If we don't have a type declaraton, we can synthesize a type from the pattern itself. */

    pub fn infer_pattern_type_instance_and_bindings<E>(
        &mut self,
        pattern: &Pattern,
    ) -> Result<(TypeInstance, Vec<(ValueName, TypeInstance)>), Error<E>> {
        let mut variable_instances = Vec::with_capacity(pattern.iter_vars().count());
        let type_instance =
            self.do_infer_pattern_type_instance_and_bindings(&mut variable_instances, pattern)?;
        Ok((type_instance, variable_instances))
    }

    fn do_infer_pattern_type_instance_and_bindings<E>(
        &mut self,
        variable_instances: &mut Vec<(ValueName, TypeInstance)>,
        pattern: &Pattern,
    ) -> Result<TypeInstance, Error<E>> {
        use Pattern as P;
        match pattern {
            P::Blank(_) => Ok(self.create_inference_variable_type_instance()),
            P::Unit => Ok(TypeInstance::unit()),
            P::Var(var_name) => {
                if variable_instances
                    .iter()
                    .find(|(bound_name, _)| bound_name == var_name)
                    .is_some()
                {
                    Err(Error::RepeatedVariableNameInPattern(var_name.clone()))
                } else {
                    let type_instance = self.create_inference_variable_type_instance();
                    variable_instances.push((var_name.clone(), type_instance.clone()));
                    Ok(type_instance)
                }
            }
            P::Tuple(elements) => {
                let type_instances = elements
                    .iter()
                    .map(|e| {
                        self.do_infer_pattern_type_instance_and_bindings(variable_instances, e)
                    })
                    .collect::<Result<Vec<_>, Error<E>>>()?;
                Ok(TypeInstance::tuple(&type_instances))
            }
        }
    }
}
