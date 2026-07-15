use crate::global_type_decl::{GlobalTypeDecl, GlobalTypeDeclExpr};
use crate::names::{TypeName, TypeVarName, ValueName};
use crate::type_expr;
use std::collections::HashMap;
use type_expr::TypeExpr;

/* Errors reflect problems during unification and similar operations. We also provide a hook for
extending with other errors. This supports nested use of the type logic context. */

#[derive(Debug)]
pub enum Error<E> {
    CyclicResolution,
    SkolemEscape(usize, TypeVarName),
    TypeIsNotATuple(MetaVarTypeExpr),
    TupleSizeMismatch(usize, usize),
    TypeNameMismatch(TypeName, TypeName),
    SkolemMismatch(usize, TypeVarName, usize, TypeVarName),
    TypeIsNotAFunction(TypeInstance),
    TypeMismatch(TypeInstance, TypeInstance),
    RepeatedVariableNameInPattern(ValueName),
    InternalErrorUnresolvedAlreadyResolved,
    InternalErrorTypeVarsDisallowed,
    Ext(E),
}

impl<E: std::fmt::Display> std::fmt::Display for Error<E> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> Result<(), std::fmt::Error> {
        match self {
            Error::CyclicResolution => write!(f, "Cyclic type resolution"),
            Error::SkolemEscape(skolem_index, type_var_name) => write!(
                f,
                "Insufficient polymorphsm. The rigid type (skolem) {}:{} escaped its context.",
                type_var_name, skolem_index
            ),
            Error::TupleSizeMismatch(size_a, size_b) => write!(
                f,
                "Could not unify tuples of sizes {} and {}.",
                size_a, size_b
            ),
            Error::TypeNameMismatch(type_name_a, type_name_b) => write!(
                f,
                "Could not unify types with names {} and {}.",
                type_name_a, type_name_b
            ),
            Error::TypeIsNotAFunction(type_instance) => {
                write!(f, "Type {} is not a function.", type_instance)
            }
            Error::TypeIsNotATuple(type_instance) => {
                write!(f, "Type {} is not a tuple.", type_instance)
            }
            Error::SkolemMismatch(
                skolem_index_a,
                skolem_type_var_name_a,
                skolem_index_b,
                skolem_type_var_name_b,
            ) => write!(
                f,
                "Could not unify the rigid types (skolems) with {}:{} and {}:{}.",
                skolem_type_var_name_a, skolem_index_a, skolem_type_var_name_b, skolem_index_b
            ),
            Error::TypeMismatch(type_instance_a, type_instance_b) => {
                write!(
                    f,
                    "Could not unify the types {:#?} and {:#?}.",
                    type_instance_a, type_instance_b
                )
            }
            Error::RepeatedVariableNameInPattern(var_name) => write!(
                f,
                "The variable {} appears multiple times within the pattern",
                var_name
            ),
            Error::Ext(e) => write!(f, "{}", e),
            Error::InternalErrorUnresolvedAlreadyResolved => write!(
                f,
                "Internal Error: We failed to prevent multiple resolutions of a type inference variable"
            ),
            Error::InternalErrorTypeVarsDisallowed => write!(
                f,
                "Internal Error: We should have eliminated type variables before attempting unification"
            ),
        }
    }
}

/*

When checking universal quantification, we are checking that for any
type we substitute for a universally quantified type variable, the code will
be able to type check correctly. If it will work for any type, then it will
work for a type we just made up. And if it will work for a type we just
made up with no other special properties, then it should work for any type
— given that we have no way of writing code that checks the type at runtime
and alters the behavior. This is born the "skolem constant". Skolem constants
represent made up types and to check universal quantification, we make up
a type (represented by a skolem constant) and substitute it in for the type
variable. Such an imaginary type must not, however, escape the bounds in
which it was imagined. For example, how would code beyond that scope be able
to accept or produce such an imaginary type? So, to introduce skolem constants,
we need to introduce scopes around their creation. There are a couple of places
one could do this, but, for our current concerns, the most logical place is when
converting a type declaration to a checkable form by skolemizing the universal
type variables in that declaration. Since lambda calculus expressions form
trees, these scopes will nest and we can track scope identity — for any scopes
that matter — based on depth. We create a skolem constant at a particular
depth and we need to make sure it enters into no computations in the type
checker outside of that depth. We do this in two ways. First, we make sure
that the code that generates a scope returns unit (or error). This means that
the skolem constant will not escape via the return from the code managing
the nested scope. This leaves inference variable resolution as a way to build
a path from an outer scope to the skolem constant in an inner scope. Hence,
we track what scope an inference variable is reachable from and disallow
a resolution that will expose a more deeply nested skolem constant. If
inference variable A resolves to a type expression that leads to inference
variable B, then the reachable from depth for B must be less than or equal
to that for A. We assign an initial reachable from depth value to inference
variables as we create them based on the current scope depth and then revise
this downward as they become reachable from less deeply nested inference
variables. We forbid exposing a skolem constant to a variable that is less
deeply nested than itself. Or this is almost the story. When we implement
universal quantification, it is possible that as part of type checking, we
will need to introduce new skolem constants and these might need to unify
with inference variables from instantiating variable references. This all
happens in one place, but the sequencing may not be right for our purposes
since we will not know whether we need to skolemize a wanted universal
quantification. We observe, however, that, at instantiation, the new type
instances have not established their scope since they are neither directly
accessible (without walking the type expression) nor tied to another reachable
inference variable via resolution. So, we instantiate variables at infinite
scope which is effectively unscoped.

Finally, while we do not use this, this mechanism would also enable local
let generalization because it provides a way to tell whether an inference
variable will be permanently unresolved and hence should/could be populated
with a type variable.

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

    fn gen_and_replace_free_type_vars<F>(
        &self,
        gen_replacement: &mut F,
    ) -> (Self, Vec<ActiveTypeVarEntry>)
    where
        F: FnMut(&TypeVarName) -> Option<MetaVarTypeExpr>,
    {
        let free_type_vars = self.find_free_type_vars();
        let replacements = free_type_vars
            .into_iter()
            .filter_map(|free_type_var_name| {
                gen_replacement(&free_type_var_name)
                    .map(|replacement| (free_type_var_name, replacement))
            })
            .collect::<Vec<_>>();
        let new_type_expr = self.replace_free_type_vars(&replacements);
        let new_active_type_vars = replacements
            .into_iter()
            .map(|(type_var_name, replacement)| ActiveTypeVarEntry::new(type_var_name, replacement))
            .collect::<Vec<_>>();
        (new_type_expr, new_active_type_vars)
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
    fn via_free_type_var_replacement<F>(
        type_expr: &MetaVarTypeExpr,
        gen_replacement: &mut F,
    ) -> (Self, Vec<ActiveTypeVarEntry>)
    where
        F: FnMut(&TypeVarName) -> MetaVar,
    {
        let (final_type_expr, var_replacements) =
            type_expr.gen_and_replace_free_type_vars(&mut |tv_name| {
                Some(MetaVarTypeExpr::ext(gen_replacement(tv_name)))
            });
        (Self { t: final_type_expr }, var_replacements)
    }

    fn new_trust_me(t: MetaVarTypeExpr) -> Self {
        Self { t }
    }

    fn meta_var(mv: MetaVar) -> Self {
        Self {
            t: TypeExpr::ext(mv),
        }
    }

    pub fn named(type_name: TypeName) -> Self {
        Self {
            t: TypeExpr::named(type_name),
        }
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
    fn convert_to_inference_variable_type_instance(self) -> TypeInstance {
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
    replacement_type_expr: MetaVarTypeExpr,
}

impl ActiveTypeVarEntry {
    fn new(type_var_name: TypeVarName, replacement_type_expr: MetaVarTypeExpr) -> Self {
        ActiveTypeVarEntry {
            type_var_name,
            replacement_type_expr,
        }
    }
}

/* We wrap want types so that we can apply special treatment.  Note that this
does not implement clone.  */

pub struct WantTypeInstance {
    t: TypeInstance,
}

impl WantTypeInstance {
    pub fn new_from_unresolved_inference(unresolved_inference: UnresolvedInference) -> Self {
        Self {
            t: unresolved_inference.convert_to_inference_variable_type_instance(),
        }
    }

    fn new_from_type_instance(type_instance: TypeInstance) -> Self {
        Self { t: type_instance }
    }

    pub fn unit() -> Self {
        Self::new_from_type_instance(TypeInstance::unit())
    }

    pub fn named(type_name: TypeName) -> Self {
        Self::new_from_type_instance(TypeInstance::named(type_name))
    }

    /* We can construct a want type instance by placing a normal type
    instance ahead of it. */

    pub fn func(
        param_have_type_instance: HaveTypeInstance,
        result_want_type_instance: Self,
    ) -> Self {
        Self::new_from_type_instance(TypeInstance::func(
            param_have_type_instance.t,
            result_want_type_instance.t,
        ))
    }

    pub fn tuple(elements: Vec<WantTypeInstance>) -> Self {
        let type_instances = elements.into_iter().map(|want| want.t).collect::<Vec<_>>();
        Self::new_from_type_instance(TypeInstance::tuple(&type_instances))
    }

    /* We can clone a want type instance and flow it down two branches
    for type checking. */

    pub fn with_fork<E, F>(self, inner: F) -> Result<(), Error<E>>
    where
        F: FnOnce(Self, Self) -> Result<(), Error<E>>,
    {
        let other = Self::new_from_type_instance(self.t.clone());
        inner(self, other)
    }
}

/* We similarly wrap have type instances so that we can force further
constraints on them.  */

#[derive(Clone)]
pub struct HaveTypeInstance {
    t: TypeInstance,
}

impl HaveTypeInstance {
    fn new_from_type_instance(type_instance: TypeInstance) -> Self {
        Self { t: type_instance }
    }

    pub fn func(
        param_want_type_instance: WantTypeInstance,
        result_have_type_instance: Self,
    ) -> Self {
        /* The parameter of a functional have type instance can be anything. The result must be a have type instance. */
        Self::new_from_type_instance(TypeInstance::func(
            param_want_type_instance.t,
            result_have_type_instance.t,
        ))
    }

    pub fn tuple(elements: Vec<Self>) -> Self {
        let elements_type_instances: Vec<TypeInstance> = elements
            .into_iter()
            .map(|have_element| have_element.t)
            .collect();
        Self::new_from_type_instance(TypeInstance::tuple(&elements_type_instances))
    }

    pub fn meta_var(mv: MetaVar) -> Self {
        Self::new_from_type_instance(TypeInstance::meta_var(mv))
    }

    pub fn unit() -> Self {
        Self::new_from_type_instance(TypeInstance::unit())
    }

    pub fn named(type_name: TypeName) -> Self {
        Self::new_from_type_instance(TypeInstance::named(type_name))
    }
}

pub struct Context {
    current_scope_depth: ScopeDepth,
    inferences: Vec<InferenceEntry>,
    skolems: Vec<SkolemEntry>,
    active_type_vars: Vec<(TypeVarName, MetaVarTypeExpr)>,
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

    fn create_skolem_type_expr(&mut self, type_var_name: TypeVarName) -> MetaVarTypeExpr {
        TypeExpr::ext(self.create_skolem_meta_var(type_var_name))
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
    fn create_inference_id_at_scope_depth(&mut self, at_scope_depth: ScopeDepth) -> InferenceId {
        let inference_id = InferenceId {
            id: self.inferences.len(),
        };
        self.inferences.push(InferenceEntry {
            reachable_from_depth: at_scope_depth,
            opt_resolution: None,
        });
        inference_id
    }

    fn create_inference_variable_meta_var_at_scope_depth(
        &mut self,
        at_scope_depth: ScopeDepth,
    ) -> MetaVar {
        MetaVar::Inference(self.create_inference_id_at_scope_depth(at_scope_depth))
    }

    fn create_inference_variable_type_instance_at_scope_depth(
        &mut self,
        at_scope_depth: ScopeDepth,
    ) -> TypeInstance {
        TypeInstance::meta_var(
            self.create_inference_variable_meta_var_at_scope_depth(at_scope_depth),
        )
    }

    fn create_inference_variable_type_instance_at_current_scope_depth(&mut self) -> TypeInstance {
        self.create_inference_variable_type_instance_at_scope_depth(self.current_scope_depth)
    }

    fn create_inference_variable_type_instance_unscoped(&mut self) -> TypeInstance {
        self.create_inference_variable_type_instance_at_scope_depth(ScopeDepth::MAX)
    }

    pub fn create_inference_variable_want_have_type_instances_at_current_scope_depth(
        &mut self,
    ) -> (WantTypeInstance, HaveTypeInstance) {
        let type_instance = self.create_inference_variable_type_instance_at_current_scope_depth();
        (
            WantTypeInstance::new_from_type_instance(type_instance.clone()),
            HaveTypeInstance::new_from_type_instance(type_instance),
        )
    }

    fn create_inference_variable_type_expr_unscoped(&mut self) -> MetaVarTypeExpr {
        /* We create the type instance and de-reference because it's logic is
        more restrictive about what it can create. */
        self.create_inference_variable_type_instance_unscoped().t
    }

    fn get_opt_resolution(&self, inference_id: InferenceId) -> Option<TypeInstance> {
        self.inferences[inference_id.id].opt_resolution.clone()
    }

    fn get_reachable_from_depth(&self, inference_id: InferenceId) -> ScopeDepth {
        self.inferences[inference_id.id].reachable_from_depth
    }

    pub fn with_unresolved_inference_at_current_scope_depth<E, F>(
        &mut self,
        inner: F,
    ) -> Result<HaveTypeInstance, E>
    where
        F: FnOnce(&mut Self, UnresolvedInference) -> Result<(), E>,
    {
        // This function is going to return type information tied from the resolution
        // (if any) of this inference. That puts it at risk for leakng a skolem
        // constant. Hence, create the id at the current scope.
        let inference_id = self.create_inference_id_at_scope_depth(self.current_scope_depth);
        inner(self, UnresolvedInference { inference_id })?;
        // Do a little pruning in case this inference existed only to be resolved.
        match self.get_opt_resolution(inference_id) {
            Some(resolution) => Ok(HaveTypeInstance::new_from_type_instance(resolution)),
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

        for mv in self.pruned_iter_type_instance_meta_vars(proposed_resolution) {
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
        // We could address this with multiple vectors so that we can choose not to
        // change the resolutions, but then we have a bigger handwave about keeping
        // things in sync.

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
        TypeInstance::new_trust_me(type_instance.t.bind(&mut |mv| match mv {
            MetaVar::Inference(inference_id) => {
                match self.inferences[inference_id.id].opt_resolution.clone() {
                    Some(resolution) => self.prune_resolved_inferences(resolution).t,
                    None => TypeExpr::ext(mv.clone()),
                }
            }
            MetaVar::Skolem(_) => TypeExpr::ext(mv.clone()),
        }))
    }
}

/* Iterate a type expression following resolved inference variables as we go
and reporting type extensions. */

impl Context {
    fn pruned_iter_type_instance_meta_vars<'a>(
        &'a self,
        type_instance: &'a TypeInstance,
    ) -> PrunedIterMetaVars<'a> {
        PrunedIterMetaVars {
            ctx: self,
            stack: vec![&type_instance.t],
        }
    }
}

struct PrunedIterMetaVars<'a> {
    ctx: &'a Context,
    stack: Vec<&'a MetaVarTypeExpr>,
}

impl<'a> std::iter::Iterator for PrunedIterMetaVars<'a> {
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
                MetaVarTypeExpr::ForAll(for_all) => self.stack.push(&for_all.sub_expr),
            }
        }

        None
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
            self.active_type_vars
                .push((entry.type_var_name, entry.replacement_type_expr));
        }
        let r = inner(self);
        self.active_type_vars.truncate(old_active_type_vars_height);
        r
    }
}

/* Type checking */

impl Context {
    pub fn check_want_have<E>(
        &mut self,
        want_type_instance: WantTypeInstance,
        have_type_instance: HaveTypeInstance,
    ) -> Result<(), Error<E>> {
        self.check_want_have_instance(want_type_instance.t, have_type_instance.t)
    }

    fn check_want_have_instance<E>(
        &mut self,
        entry_want_type_instance: TypeInstance,
        entry_have_type_instance: TypeInstance,
    ) -> Result<(), Error<E>> {
        let pruned_want_instance = self.prune_instance(entry_want_type_instance);
        let pruned_have_instance = self.prune_instance(entry_have_type_instance);

        match (&pruned_want_instance.t, &pruned_have_instance.t) {
            // Handle inference variables
            (TypeExpr::Ext(MetaVar::Inference(want_inference_id)), _) => {
                match self.try_resolve_inference(*want_inference_id, &pruned_have_instance) {
                    ResolutionResult::Success => Ok(()),
                    ResolutionResult::AlreadyResolved(resolution) => {
                        self.check_want_have_instance(resolution, pruned_have_instance)
                    }
                    ResolutionResult::BadResolution(error) => Err(error),
                }
            }
            (_, TypeExpr::Ext(MetaVar::Inference(have_inference_id))) => {
                match self.try_resolve_inference(*have_inference_id, &pruned_want_instance) {
                    ResolutionResult::Success => Ok(()),
                    ResolutionResult::AlreadyResolved(resolution) => {
                        self.check_want_have_instance(pruned_want_instance, resolution)
                    }
                    ResolutionResult::BadResolution(error) => Err(error),
                }
            }
            // Handle function to function
            (TypeExpr::Func(want_func_expr), TypeExpr::Func(have_func_expr)) => {
                self.check_want_have_instance(
                    TypeInstance::new_trust_me(have_func_expr.param.clone()),
                    TypeInstance::new_trust_me(want_func_expr.param.clone()),
                )?;
                self.check_want_have_instance(
                    TypeInstance::new_trust_me(want_func_expr.result.clone()),
                    TypeInstance::new_trust_me(have_func_expr.result.clone()),
                )
            }
            // Handle tuple-to-tuple
            (TypeExpr::Tuple(want_elements), TypeExpr::Tuple(have_elements)) => {
                if want_elements.len() == have_elements.len() {
                    want_elements.iter().zip(have_elements.iter()).try_for_each(
                        |(want_element, have_element)| {
                            self.check_want_have_instance(
                                TypeInstance::new_trust_me(want_element.clone()),
                                TypeInstance::new_trust_me(have_element.clone()),
                            )
                        },
                    )
                } else {
                    Err(Error::TupleSizeMismatch(
                        want_elements.len(),
                        have_elements.len(),
                    ))
                }
            }
            // Deskolemize want
            (TypeExpr::ForAll(want_for_all_expr), _) => self.with_skolemized_for_all(
                want_for_all_expr,
                |inner_self, skolemized_want_sub_expr| {
                    inner_self.check_want_have_instance(
                        TypeInstance::new_trust_me(skolemized_want_sub_expr),
                        pruned_have_instance,
                    )
                },
            ),
            // Instantiate have
            (_, TypeExpr::ForAll(have_for_all_expr)) => {
                // Instantiate the quantization. New inference variables are unscoped because
                // they are unreachable at this point outside of the checking/unification logic.
                let instantiated_have_sub_expr =
                    self.instantiate_have_for_all_unscoped(have_for_all_expr);
                self.check_want_have_instance(
                    pruned_want_instance,
                    TypeInstance::new_trust_me(instantiated_have_sub_expr),
                )
            }
            // Otherwise, unify
            _ => self.unify(pruned_want_instance, pruned_have_instance),
        }
    }

    /* Pruning follows inference variable resolutions until we get to something that is either
    not an inference variable or is not resolved.  */

    fn prune_instance(&self, type_instance: TypeInstance) -> TypeInstance {
        if let MetaVarTypeExpr::Ext(MetaVar::Inference(inferenced_id)) = &type_instance.t {
            match self.inferences[inferenced_id.id].opt_resolution.clone() {
                Some(resolution) => self.prune_instance(resolution),
                None => type_instance,
            }
        } else {
            type_instance
        }
    }

    /* Pruning want and have type instances just needs to rewrap after pruning. */

    fn prune_want_type_instance(&self, want_type_instance: WantTypeInstance) -> WantTypeInstance {
        WantTypeInstance::new_from_type_instance(self.prune_instance(want_type_instance.t))
    }

    fn prune_have_type_instance(&self, want_type_instance: HaveTypeInstance) -> HaveTypeInstance {
        HaveTypeInstance::new_from_type_instance(self.prune_instance(want_type_instance.t))
    }

    /* Unification: When we want to force two types to be equal to each other. Use the check_want_have logic when we
    only care that one satisfies the other.

    Note that we work with type instances but we instantly unwrap them into type expressions. This makes type
    variables an error, but if we have handled the instance logic correctly, that should have been guaranteed above.
    We will rewrap as type instances if need be since we know the parts came from type instances. */

    /* Unification works on type expressions that are expected to derive from type instances — i.e., and
    hence have no free type variables. */

    fn unify<E>(
        &mut self,
        entry_instance_a: TypeInstance,
        entry_instance_b: TypeInstance,
    ) -> Result<(), Error<E>> {
        let pruned_instance_a = self.prune_instance(entry_instance_a);
        let pruned_instance_b = self.prune_instance(entry_instance_b);

        match (&pruned_instance_a.t, &pruned_instance_b.t) {
            /* We should not have free type variables at this point */
            (MetaVarTypeExpr::TypeVar(_), _) | (_, MetaVarTypeExpr::TypeVar(_)) => {
                Err(Error::InternalErrorTypeVarsDisallowed)
            }
            (MetaVarTypeExpr::Ext(MetaVar::Inference(inference_id_a)), _) => {
                match self.try_resolve_inference(*inference_id_a, &pruned_instance_b) {
                    ResolutionResult::Success => Ok(()),
                    ResolutionResult::AlreadyResolved(existing_resolution) => {
                        self.unify(existing_resolution, pruned_instance_b)
                    }
                    ResolutionResult::BadResolution(error) => Err(error),
                }
            }
            (_, MetaVarTypeExpr::Ext(MetaVar::Inference(_))) => {
                /* Unify is symmetric, so we just swap the roles of a and b and recurse to hit the
                first branch case.  */
                self.unify(pruned_instance_b, pruned_instance_a)
            }
            (MetaVarTypeExpr::Unit, MetaVarTypeExpr::Unit) => Ok(()),
            (MetaVarTypeExpr::Func(fn_type_expr_a), MetaVarTypeExpr::Func(fn_type_expr_b)) => {
                self.unify(
                    TypeInstance::new_trust_me(fn_type_expr_a.param.clone()),
                    TypeInstance::new_trust_me(fn_type_expr_b.param.clone()),
                )?;
                self.unify(
                    TypeInstance::new_trust_me(fn_type_expr_a.result.clone()),
                    TypeInstance::new_trust_me(fn_type_expr_b.result.clone()),
                )
            }
            (
                MetaVarTypeExpr::Apply(apply_type_expr_a),
                MetaVarTypeExpr::Apply(apply_type_expr_b),
            ) => {
                self.unify(
                    TypeInstance::new_trust_me(apply_type_expr_a.constructor.clone()),
                    TypeInstance::new_trust_me(apply_type_expr_b.constructor.clone()),
                )?;
                self.unify(
                    TypeInstance::new_trust_me(apply_type_expr_a.arg.clone()),
                    TypeInstance::new_trust_me(apply_type_expr_b.arg.clone()),
                )
            }
            (MetaVarTypeExpr::Tuple(elements_a), MetaVarTypeExpr::Tuple(elements_b)) => {
                let len_a = elements_a.len();
                let len_b = elements_b.len();
                if len_a == len_b {
                    for idx in 0..len_a {
                        self.unify(
                            TypeInstance::new_trust_me(elements_a[idx].clone()),
                            TypeInstance::new_trust_me(elements_b[idx].clone()),
                        )?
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
            (MetaVarTypeExpr::ForAll(_), MetaVarTypeExpr::ForAll(_)) => {
                /* Check both ways */
                self.check_want_have_instance(
                    pruned_instance_a.clone(),
                    pruned_instance_b.clone(),
                )?;
                self.check_want_have_instance(pruned_instance_b, pruned_instance_a)
            }
            (MetaVarTypeExpr::Ext(MetaVar::Skolem(_)), _)
            | (MetaVarTypeExpr::Named(_), _)
            | (MetaVarTypeExpr::Func(_), _)
            | (MetaVarTypeExpr::Apply(_), _)
            | (MetaVarTypeExpr::Tuple(_), _)
            | (MetaVarTypeExpr::ForAll(_), _)
            | (MetaVarTypeExpr::Unit, _) => {
                Err(Error::TypeMismatch(pruned_instance_a, pruned_instance_b))
            }
        }
    }
}

/* Tuple support */

impl Context {
    pub fn with_split_tuple_want_type_instance<E, F>(
        &mut self,
        tuple_size: usize,
        tuple_want_type_instance: WantTypeInstance,
        inner: F,
    ) -> Result<(), Error<E>>
    where
        F: FnOnce(&mut Self, Vec<WantTypeInstance>) -> Result<(), Error<E>>,
    {
        self.with_pruned_unquantified_want_type_instance(
            tuple_want_type_instance,
            |inner_self, pruned_unquantified_tuple_want_type_instance| {
                match &pruned_unquantified_tuple_want_type_instance.t.t {
                    MetaVarTypeExpr::Tuple(element_type_exprs) => {
                        if element_type_exprs.len() == tuple_size {
                            let element_want_type_instances = element_type_exprs
                                .iter()
                                .map(|e| TypeInstance::new_trust_me(e.clone()))
                                .map(WantTypeInstance::new_from_type_instance)
                                .collect::<Vec<_>>();
                            inner(inner_self, element_want_type_instances)
                        } else {
                            Err(Error::TupleSizeMismatch(
                                tuple_size,
                                element_type_exprs.len(),
                            ))
                        }
                    }
                    MetaVarTypeExpr::Ext(MetaVar::Inference(inference_id)) => {
                        // Pruned inference inference should be unresolved, so try to resolve it.
                        let element_type_instances: Vec<TypeInstance> =
                            std::iter::repeat_with(|| {
                                inner_self.create_inference_variable_type_instance_unscoped()
                            })
                            .take(tuple_size)
                            .collect::<Vec<_>>();
                        let tuple_type_instance = TypeInstance::tuple(&element_type_instances);
                        match inner_self.try_resolve_inference(*inference_id, &tuple_type_instance)
                        {
                            ResolutionResult::Success => inner(
                                inner_self,
                                element_type_instances
                                    .into_iter()
                                    .map(WantTypeInstance::new_from_type_instance)
                                    .collect::<Vec<_>>(),
                            ),
                            ResolutionResult::AlreadyResolved(resolution) => inner_self
                                .with_split_tuple_want_type_instance(
                                    tuple_size,
                                    WantTypeInstance::new_from_type_instance(resolution),
                                    inner,
                                ),
                            ResolutionResult::BadResolution(error) => Err(error),
                        }
                    }
                    MetaVarTypeExpr::Ext(MetaVar::Skolem(_))
                    | MetaVarTypeExpr::Unit
                    | MetaVarTypeExpr::Named(_)
                    | MetaVarTypeExpr::Func(_)
                    | MetaVarTypeExpr::Apply(_)
                    | MetaVarTypeExpr::TypeVar(_)
                    | MetaVarTypeExpr::ForAll(_) => Err(Error::TypeIsNotATuple(
                        pruned_unquantified_tuple_want_type_instance.t.t,
                    )),
                }
            },
        )
    }

    fn convert_to_pruned_unquantified_have_type_instance_unscoped(
        &mut self,
        have_type_instance: HaveTypeInstance,
    ) -> HaveTypeInstance {
        let pruned_have_type_instance = self.prune_have_type_instance(have_type_instance);
        if let MetaVarTypeExpr::ForAll(have_for_all_expr) = &pruned_have_type_instance.t.t {
            let have_instantiated_sub_expr =
                self.instantiate_have_for_all_unscoped(have_for_all_expr);
            // We had no free type variable before — a valid instance becomes a valid instance
            let instantiated_have_type_instance = HaveTypeInstance::new_from_type_instance(
                TypeInstance::new_trust_me(have_instantiated_sub_expr),
            );
            self.convert_to_pruned_unquantified_have_type_instance_unscoped(
                instantiated_have_type_instance,
            )
        } else {
            pruned_have_type_instance
        }
    }

    fn with_pruned_unquantified_want_type_instance<E, F>(
        &mut self,
        want_type_instance: WantTypeInstance,
        inner: F,
    ) -> Result<(), Error<E>>
    where
        F: FnOnce(&mut Self, WantTypeInstance) -> Result<(), Error<E>>,
    {
        let pruned_want_type_instance = self.prune_want_type_instance(want_type_instance);
        if let TypeExpr::ForAll(for_all_expr) = &pruned_want_type_instance.t.t {
            self.with_skolemized_for_all(for_all_expr, |inner_self, skolemized_sub_expr| {
                inner_self.with_pruned_unquantified_want_type_instance(
                    WantTypeInstance::new_from_type_instance(TypeInstance::new_trust_me(
                        skolemized_sub_expr,
                    )),
                    inner,
                )
            })
        } else {
            inner(self, pruned_want_type_instance)
        }
    }

    fn with_skolemized_for_all<E, F>(
        &mut self,
        for_all_expr: &type_expr::ForAll<MetaVar>,
        inner: F,
    ) -> Result<(), Error<E>>
    where
        F: FnOnce(&mut Self, MetaVarTypeExpr) -> Result<(), Error<E>>,
    {
        if for_all_expr.type_vars.is_empty() {
            inner(self, for_all_expr.sub_expr.clone())
        } else {
            self.with_nested_scope(|inner_self| {
                let skolemized_type_vars: Vec<(TypeVarName, MetaVarTypeExpr)> = for_all_expr
                    .type_vars
                    .iter()
                    .map(|tv_name| {
                        (
                            tv_name.clone(),
                            inner_self.create_skolem_type_expr(tv_name.clone()),
                        )
                    })
                    .collect();
                let skolemized_sub_expr = for_all_expr
                    .sub_expr
                    .replace_free_type_vars(&skolemized_type_vars);
                inner(inner_self, skolemized_sub_expr)
            })
        }
    }

    fn instantiate_have_for_all_unscoped(
        &mut self,
        have_for_all_expr: &type_expr::ForAll<MetaVar>,
    ) -> MetaVarTypeExpr {
        let instantiated_type_vars: Vec<(TypeVarName, MetaVarTypeExpr)> = have_for_all_expr
            .type_vars
            .iter()
            .map(|tv_name| {
                (
                    tv_name.clone(),
                    self.create_inference_variable_type_expr_unscoped(),
                )
            })
            .collect();
        have_for_all_expr
            .sub_expr
            .replace_free_type_vars(&instantiated_type_vars)
    }
}

/* TypeDecl instantiation and skolemization. Skolemization also creates a nested
scope and so operates via callbacks. */

impl Context {
    fn instantiate_type_decl_at_scope_depth(
        &mut self,
        type_decl: &TypeDecl,
        at_scope_depth: ScopeDepth,
    ) -> HaveTypeInstance {
        let (type_instance, _) =
            TypeInstance::via_free_type_var_replacement(&type_decl.type_expr, &mut |_| {
                self.create_inference_variable_meta_var_at_scope_depth(at_scope_depth)
            });
        HaveTypeInstance::new_from_type_instance(type_instance)
    }

    pub fn instantiate_type_decl_unscoped(&mut self, type_decl: &TypeDecl) -> HaveTypeInstance {
        self.instantiate_type_decl_at_scope_depth(type_decl, ScopeDepth::MAX)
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
        self.with_nested_scope(|inner_self| {
            let (skolemized_type_instance, variable_replacements) =
                inner_self.skolemize_type_decl(type_decl);
            let want_type_instance =
                WantTypeInstance::new_from_type_instance(skolemized_type_instance);
            inner(inner_self, variable_replacements, want_type_instance)
        })
    }
}

/* Global Type Decl support. Basically equivalent to the above. */

impl Context {
    fn convert_global_type_decl_to_type_decl(global_type_decl: &GlobalTypeDecl) -> TypeDecl {
        let type_decl_expr: MetaVarTypeExpr = global_type_decl.to_type_expr();
        TypeDecl::new(type_decl_expr)
    }

    pub fn instantiate_global_type_decl_unscoped(
        &mut self,
        global_type_decl: &GlobalTypeDecl,
    ) -> HaveTypeInstance {
        let type_decl = Self::convert_global_type_decl_to_type_decl(global_type_decl);
        self.instantiate_type_decl_unscoped(&type_decl)
    }

    /* We can also import a GlobalTypeDecl as a lexical TypeDecl using a stack
    of active type variables to bind as many free type variables as possible. */

    pub fn import_global_type_decl_as_lexical_type_decl(
        &self,
        global_type_decl: &GlobalTypeDecl,
    ) -> TypeDecl {
        let lexical_type_decl_expr = global_type_decl
            .to_type_expr()
            .replace_free_type_vars(&self.active_type_vars);
        TypeDecl::new(lexical_type_decl_expr)
    }
}

impl Context {
    // Split a type instance that we have as a function.
    pub fn split_function_have_type_instance<E>(
        &mut self,
        fn_have_type_instance: HaveTypeInstance,
    ) -> Result<(WantTypeInstance, HaveTypeInstance), Error<E>> {
        // Remove quantification through instantiation. We use maximal (unscoped) inference
        // variables because they are not paths that make data reachable.
        let pruned_unquantified_have_type_instance =
            self.convert_to_pruned_unquantified_have_type_instance_unscoped(fn_have_type_instance);
        match &pruned_unquantified_have_type_instance.t.t {
            MetaVarTypeExpr::Func(func_expr) => Ok((
                WantTypeInstance::new_from_type_instance(TypeInstance::new_trust_me(
                    func_expr.param.clone(),
                )),
                HaveTypeInstance::new_from_type_instance(TypeInstance::new_trust_me(
                    func_expr.result.clone(),
                )),
            )),
            MetaVarTypeExpr::Ext(MetaVar::Inference(inference_id)) => {
                // Thanks to pruning, we assume that this is unresolved
                // We create the inference variables at the maximum depth and will rely on the inference
                // resolution to adjust that reachable depth.
                let param_type_instance = self.create_inference_variable_type_instance_unscoped();
                let result_type_instance = self.create_inference_variable_type_instance_unscoped();
                let func_type_instance =
                    TypeInstance::func(param_type_instance.clone(), result_type_instance.clone());
                match self.try_resolve_inference(*inference_id, &func_type_instance) {
                    ResolutionResult::Success => Ok((
                        WantTypeInstance::new_from_type_instance(param_type_instance),
                        HaveTypeInstance::new_from_type_instance(result_type_instance),
                    )),
                    ResolutionResult::AlreadyResolved(resolution) => self
                        .split_function_have_type_instance(
                            HaveTypeInstance::new_from_type_instance(resolution),
                        ),
                    ResolutionResult::BadResolution(error) => Err(error),
                }
            }
            MetaVarTypeExpr::Unit
            | MetaVarTypeExpr::Tuple(_)
            | MetaVarTypeExpr::TypeVar(_)
            | MetaVarTypeExpr::Ext(MetaVar::Skolem(_))
            | MetaVarTypeExpr::Apply(_)
            | MetaVarTypeExpr::ForAll(_)
            | MetaVarTypeExpr::Named(_) => Err(Error::TypeIsNotAFunction(
                pruned_unquantified_have_type_instance.t,
            )),
        }
    }

    /* We can split a wanted function type into a have type for the parameter
    and a wanted type for the result. */

    pub fn with_split_function_want_type_instance<E, F>(
        &mut self,
        fn_wanted_type_instance: WantTypeInstance,
        inner: F,
    ) -> Result<(), Error<E>>
    where
        F: FnOnce(&mut Self, HaveTypeInstance, WantTypeInstance) -> Result<(), Error<E>>,
    {
        self.with_pruned_unquantified_want_type_instance(
            fn_wanted_type_instance,
            |inner_self, pruned_unquantified_fn_want_type_instance| {
                match &pruned_unquantified_fn_want_type_instance.t.t {
                    MetaVarTypeExpr::Func(func_type_expr) => inner(
                        inner_self,
                        HaveTypeInstance::new_from_type_instance(TypeInstance::new_trust_me(
                            func_type_expr.param.clone(),
                        )),
                        WantTypeInstance::new_from_type_instance(TypeInstance::new_trust_me(
                            func_type_expr.result.clone(),
                        )),
                    ),
                    MetaVarTypeExpr::Ext(MetaVar::Inference(inference_id)) => {
                        // Assume we have an unresolved inference (since we pruned) and try to resolve
                        // it with a newly created function.
                        let param_type_instance =
                            inner_self.create_inference_variable_type_instance_unscoped();
                        let result_type_instance =
                            inner_self.create_inference_variable_type_instance_unscoped();
                        let fn_type_instance = TypeInstance::func(
                            param_type_instance.clone(),
                            result_type_instance.clone(),
                        );
                        match inner_self.try_resolve_inference(*inference_id, &fn_type_instance) {
                            ResolutionResult::Success => inner(
                                inner_self,
                                HaveTypeInstance::new_from_type_instance(param_type_instance),
                                WantTypeInstance::new_from_type_instance(result_type_instance),
                            ),
                            ResolutionResult::BadResolution(error) => Err(error),
                            ResolutionResult::AlreadyResolved(resolution) => inner_self
                                .with_split_function_want_type_instance(
                                    WantTypeInstance::new_from_type_instance(resolution),
                                    inner,
                                ),
                        }
                    }
                    MetaVarTypeExpr::Unit
                    | MetaVarTypeExpr::Named(_)
                    | MetaVarTypeExpr::TypeVar(_)
                    | MetaVarTypeExpr::Apply(_)
                    | MetaVarTypeExpr::Tuple(_)
                    | MetaVarTypeExpr::ForAll(_)
                    | MetaVarTypeExpr::Ext(MetaVar::Skolem(_)) => Err(Error::TypeIsNotAFunction(
                        pruned_unquantified_fn_want_type_instance.t,
                    )),
                }
            },
        )
    }

    pub fn mark_type_decl_reachable_from_current_scope<E>(
        &mut self,
        type_decl: &TypeDecl,
    ) -> Result<(), Error<E>> {
        self.mark_meta_var_type_expr_reachable_from_current_scope(&type_decl.type_expr)
    }

    /* Mark a have type instance reachable from the current scope. */
    pub fn mark_have_type_instance_reachable_from_current_scope<E>(
        &mut self,
        have_type_instance: &HaveTypeInstance,
    ) -> Result<(), Error<E>> {
        self.mark_meta_var_type_expr_reachable_from_current_scope(&have_type_instance.t.t)
    }

    fn mark_meta_var_type_expr_reachable_from_current_scope<E>(
        &mut self,
        type_expr: &MetaVarTypeExpr,
    ) -> Result<(), Error<E>> {
        self.check_mark_meta_var_type_expr_reachable_from_current_scope(type_expr)?;
        self.reduce_reachable_from_depth_for_type_instance(self.current_scope_depth, type_expr);
        Ok(())
    }

    fn check_mark_meta_var_type_expr_reachable_from_current_scope<E>(
        &self,
        type_expr: &MetaVarTypeExpr,
    ) -> Result<(), Error<E>> {
        let _ = type_expr.iter_extensions().try_for_each(|mv| match mv {
            MetaVar::Inference(inference_id) => match self.get_opt_resolution(*inference_id) {
                Some(resolution) => self
                    .check_mark_meta_var_type_expr_reachable_from_current_scope::<E>(&resolution.t),
                None => Ok(()),
            },
            MetaVar::Skolem(skolem_id) => {
                if self.current_scope_depth < self.skolems[skolem_id.id].depth {
                    Err(Error::SkolemEscape(
                        skolem_id.id,
                        self.skolems[skolem_id.id].type_var_name.clone(),
                    ))
                } else {
                    Ok(())
                }
            }
        });
        Ok(())
    }
}
