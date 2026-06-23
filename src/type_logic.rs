use crate::global_type_decl::{GlobalTypeDecl, GlobalTypeDeclExpr};
use crate::names::{TypeName, TypeVarName, ValueName};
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
    TypeMismatch(TypeInstance, TypeInstance),
    RepeatedVariableNameInPattern(ValueName),
    TypeDeclarationDoesNotMatchUnitPattern(TypeDeclExpr),
    TypeDeclarationDoesNotMatchTuplePattern(TypeDeclExpr),
    InternalErrorUnresolvedAlreadyResolved,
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

type TypeInstanceExpr = TypeExpr<MetaVar>;

#[derive(Clone)]
pub struct TypeInstance {
    t: TypeExpr<MetaVar>
}

impl TypeInstance {
    pub fn new(t: TypeExpr<MetaVar>) -> Self {
        Self{ t }
    }

    pub fn meta_var(mv: MetaVar) -> Self {
        Self{ t: TypeExpr::ext(mv) }
    }

    pub fn named(type_name: &TypeName) -> Self {
        Self::new(TypeExpr::named(type_name))
    }
}

impl std::fmt::Display for TypeInstance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> Result<(), std::fmt::Error> {
        write!( f, "{}", self.t )
    }
}

impl std::fmt::Debug for TypeInstance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> Result<(), std::fmt::Error> {
        write!( f, "{:#?}", self.t )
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
    opt_resolution: Option<TypeInstanceExpr>,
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

/* Declarations can also include type variables to be filled in when
checking or instantiating the declaration. */

pub type TypeDeclExpr = TypeExpr<DeclExtension>;

impl TypeDeclExpr {
    pub fn type_var(tv_name: TypeVarName) -> Self {
        Self::ext(DeclExtension::TypeVar(tv_name))
    }

    pub fn skolem(skolem_id: SkolemId) -> Self {
        Self::ext(DeclExtension::Skolem(skolem_id))
    }
}

/* We wrap the type declaration expression in a structure. */

#[derive(Clone)]
pub struct TypeDecl {
    type_expr: TypeDeclExpr,
}

impl TypeDecl {
    pub fn new(type_expr: TypeDeclExpr) -> Self {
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

#[derive(Clone)]
pub enum DeclExtension {
    TypeVar(TypeVarName),
    Skolem(SkolemId),
}

impl std::fmt::Display for DeclExtension {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> Result<(), std::fmt::Error> {
        match self {
            DeclExtension::TypeVar(type_var_name) => write!(f, "{}", type_var_name),
            DeclExtension::Skolem(skolem_id) => write!(f, "sk_{}", skolem_id.id),
        }
    }
}

impl std::fmt::Debug for DeclExtension {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> Result<(), std::fmt::Error> {
        match self {
            DeclExtension::TypeVar(type_var_name) => write!(f, "{:#?}", type_var_name),
            DeclExtension::Skolem(skolem_id) => write!(f, "sk_{}", skolem_id.id),
        }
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
    skolem_id: SkolemId,
}

impl ActiveTypeVarEntry {
    fn new(type_var_name: &TypeVarName, skolem_id: SkolemId) -> Self {
        ActiveTypeVarEntry {
            type_var_name: type_var_name.clone(),
            skolem_id,
        }
    }
}

/* We wrap want types so that we can apply special treatment.  Note that this
does not implement clone.  */

pub struct WantTypeInstance {
    want_instance: TypeInstance,
}

// FIXME: This needs to go away to preserve scoping. The logic in the checker
// should do a scoped conversion of a CheckType to a CheckType that does a
// want type.

impl WantTypeInstance {
    pub fn convert_to_type_instance(self) -> TypeInstance {
        self.want_instance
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
    pub fn create_skolem_id(&mut self, type_var_name: TypeVarName) -> SkolemId {
        let skolem_id = SkolemId {
            id: self.skolems.len(),
        };
        self.skolems.push(SkolemEntry {
            depth: self.current_scope_depth,
            type_var_name,
        });
        skolem_id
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
    AlreadyResolved(TypeInstanceExpr),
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

    fn get_opt_resolution(&self, inference_id: InferenceId) -> Option<TypeInstanceExpr> {
        self.inferences[inference_id.id].opt_resolution.clone()
    }

    fn get_reachable_from_depth(&self, inference_id: InferenceId) -> ScopeDepth {
        self.inferences[inference_id.id].reachable_from_depth
    }

    pub fn with_unresolved_inference<E, F>(&mut self, inner: F) -> Result<TypeInstance, E>
    where
        F: FnOnce(&mut Self, UnresolvedInference) -> Result<(), E>,
    {
        let inference_id = self.create_inference_id();
        inner(self, UnresolvedInference { inference_id })?;
        // Do a little pruning in case this inference existed only to be resolved.
        match self.get_opt_resolution(inference_id) {
            Some(resolution) => Ok(TypeInstance::new(resolution)),
            None => Ok(TypeInstance::meta_var(MetaVar::Inference(inference_id))),
        }
    }

    pub fn resolve_unresolved_inference<E>(
        &mut self,
        unresolved_inference: UnresolvedInference,
        proposed_resolution: TypeInstance,
    ) -> Result<(), Error<E>> {
        match self.try_resolve_inference(unresolved_inference.inference_id, &proposed_resolution.t) {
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
        proposed_resolution: &TypeInstanceExpr,
    ) -> ResolutionResult<E> {
        // Exit fast if the target is already resolved.

        if let Some(existing_resolution) = self.get_opt_resolution(target_inference_id) {
            return ResolutionResult::AlreadyResolved(existing_resolution.clone());
        }

        // Handle resolution with another inference specially.

        if let TypeExpr::Ext(MetaVar::Inference(resolution_inference_id_ref)) =
            proposed_resolution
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
                    &TypeInstanceExpr::ext(MetaVar::Inference(target_inference_id)),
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
            proposed_resolution,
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
        type_instance_expr: &TypeInstanceExpr,
    ) {
        type_instance_expr.iter().for_each(|mv| match mv {
            MetaVar::Inference(inference_id_ref) => {
                let inference_id = *inference_id_ref;
                if new_depth < self.get_reachable_from_depth(inference_id) {
                    if let Some(resolution) = self.get_opt_resolution(inference_id) {
                        self.reduce_reachable_from_depth_for_type_instance(new_depth, &resolution)
                    }
                    self.inferences[inference_id.id].reachable_from_depth = new_depth;
                }
            }
            MetaVar::Skolem(_) => (),
        })
    }

    /* Compact out all of the resolutions in a type expression so that inference
    variables only appear at the leaves. */

    fn prune_resolved_inferences(&mut self, type_instance_expr: &TypeInstanceExpr) -> TypeInstanceExpr {
        type_instance_expr.bind(&mut |mv| match mv {
            MetaVar::Inference(inference_id) => {
                match self.inferences[inference_id.id].opt_resolution.clone() {
                    Some(resolution) => self.prune_resolved_inferences(&resolution),
                    None => TypeInstanceExpr::ext(mv.clone()),
                }
            }
            MetaVar::Skolem(_) => TypeInstanceExpr::ext(mv.clone()),
        })
    }
}

/* Iterate a type expression following resolved inference variables as we go
and reporting type extensions. */

impl Context {
    fn pruned_iter_type_instance<'a>(&'a self, type_instance_expr: &'a TypeInstanceExpr) -> PrunedIter<'a> {
        PrunedIter {
            ctx: self,
            stack: vec![type_instance_expr],
        }
    }
}

struct PrunedIter<'a> {
    ctx: &'a Context,
    stack: Vec<&'a TypeInstanceExpr>,
}

impl<'a> std::iter::Iterator for PrunedIter<'a> {
    type Item = &'a MetaVar;

    fn next(&mut self) -> Option<Self::Item> {
        while let Some(top_instance) = self.stack.pop() {
            use TypeInstanceExpr as TI;
            match top_instance {
                TI::Ext(x) => {
                    if let MetaVar::Inference(inference_id) = x {
                        match &self.ctx.inferences[inference_id.id].opt_resolution {
                            Some(res) => self.stack.push(res),
                            None => return Some(x),
                        }
                    }
                }
                TI::Unit => (),
                TI::Named(_) => (),
                TI::Func(func_expr) => {
                    self.stack.push(&func_expr.result);
                    self.stack.push(&func_expr.param);
                }
                TI::Apply(apply_expr) => {
                    self.stack.push(&apply_expr.arg);
                    self.stack.push(&apply_expr.constructor);
                }
                TI::Tuple(elements) => {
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
        type_instance_a: &TypeInstanceExpr,
        type_instance_b: &TypeInstanceExpr,
    ) -> Result<(), Error<E>> {
        use TypeInstanceExpr as TI;
        match (type_instance_a, type_instance_b) {
            (TI::Ext(MetaVar::Inference(inference_id_a)), _) => {
                match self.try_resolve_inference(*inference_id_a, type_instance_b) {
                    ResolutionResult::Success => Ok(()),
                    ResolutionResult::AlreadyResolved(existing_resolution) => {
                        self.unify(&existing_resolution, type_instance_b)
                    }
                    ResolutionResult::BadResolution(error) => Err(error),
                }
            }
            (_, TI::Ext(MetaVar::Inference(_))) => {
                /* Unify is symmetric, so we just swap the roles of a and b and recurse to hit the
                first branch case.  */
                self.unify(type_instance_b, type_instance_a)
            }
            (TI::Unit, TI::Unit) => Ok(()),
            (TI::Func(fn_type_expr_a), TI::Func(fn_type_expr_b)) => {
                self.unify(&fn_type_expr_a.param, &fn_type_expr_b.param)?;
                self.unify(&fn_type_expr_a.result, &fn_type_expr_b.result)
            }
            (TI::Apply(apply_type_expr_a), TI::Apply(apply_type_expr_b)) => {
                self.unify(
                    &apply_type_expr_a.constructor,
                    &apply_type_expr_b.constructor,
                )?;
                self.unify(&apply_type_expr_a.arg, &apply_type_expr_b.arg)
            }
            (TI::Tuple(elements_a), TI::Tuple(elements_b)) => {
                let len_a = elements_a.len();
                let len_b = elements_b.len();
                if len_a == len_b {
                    for idx in 0..len_a {
                        self.unify(&elements_a[idx], &elements_b[idx])?
                    }
                    Ok(())
                } else {
                    Err(Error::TupleSizeMismatch(len_a, len_b))
                }
            }
            (TI::Named(type_name_a), TI::Named(type_name_b)) => {
                if type_name_a == type_name_b {
                    Ok(())
                } else {
                    Err(Error::TypeNameMismatch(
                        type_name_a.clone(),
                        type_name_b.clone(),
                    ))
                }
            }
            (TI::Ext(MetaVar::Skolem(skolem_id_a)), TI::Ext(MetaVar::Skolem(skolem_id_b))) => {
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
            (TI::Ext(MetaVar::Skolem(_)), _)
            | (TI::Named(_), _)
            | (TI::Func(_), _)
            | (TI::Apply(_), _)
            | (TI::Tuple(_), _)
            | (TI::Unit, _) => Err(Error::TypeMismatch(
                TypeInstance::new(type_instance_a.clone()),
                TypeInstance::new(type_instance_b.clone()),
            )),
        }
    }
}

/* Generalization */

impl Context {
    pub fn generalize_type_instance(&mut self, instance_type: TypeInstance) -> GlobalTypeDecl {
        let pruned = self.prune_resolved_inferences(&instance_type.t);
        let mut synthetic_variables: HashMap<InferenceId, GlobalTypeDeclExpr> = HashMap::new();
        let mut synthetic_counter = 0;
        let type_decl_expr = pruned.bind(&mut |mv| match &mv {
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
        new_active_type_vars: &[ActiveTypeVarEntry],
        inner: F,
    ) -> R
    where
        F: FnOnce(&mut Self) -> R,
    {
        let old_active_type_vars_height = self.active_type_vars.len();
        for entry in new_active_type_vars.iter() {
            self.active_type_vars.push(entry.clone());
        }
        let r = inner(self);
        self.active_type_vars.truncate(old_active_type_vars_height);
        r
    }

    /* We will search the stack using a linear search. This should not be expensive since there
    are generally few type variables in play. */

    fn find_active_type_var_replacement(
        &self,
        type_var_name: &TypeVarName,
    ) -> Option<TypeDeclExpr> {
        self.active_type_vars
            .iter()
            .rev()
            .find(|entry| entry.type_var_name == *type_var_name)
            .map(|entry| TypeDeclExpr::skolem(entry.skolem_id))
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
        inner(
            self,
            WantTypeInstance {
                want_instance: type_instance,
            },
        )
    }
}

/* Type checking */

impl Context {
    pub fn check_want_have<E>(
        &mut self,
        want_type_instance: WantTypeInstance,
        have_type_instance: TypeInstance,
    ) -> Result<(), Error<E>> {
        // Without higher-rank types, this just becomes unify
        self.unify(&want_type_instance.want_instance.t, &have_type_instance.t)
    }
}

/* Type splitting: FIXME: These could be smarter about the happy case and generate better errors
about the unhappy case. */

impl Context {
    pub fn with_split_want_function<E, F>(
        &mut self,
        fn_want_type_instance: WantTypeInstance,
        inner: F,
    ) -> Result<(), Error<E>>
    where
        F: FnOnce(&mut Self, TypeInstance, TypeInstance) -> Result<(), Error<E>>,
    {
        let param_type_instance = self.create_inference_variable_type_instance();
        let result_type_instance = self.create_inference_variable_type_instance();
        let split_type_instance =
            TypeInstanceExpr::func(param_type_instance.t.clone(), result_type_instance.t.clone());
        self.unify(&fn_want_type_instance.want_instance.t, &split_type_instance)?;
        inner(self, param_type_instance, result_type_instance)
    }

    pub fn with_split_want_tuple<E, F>(
        &mut self,
        tuple_size: usize,
        tuple_want_type_instance: WantTypeInstance,
        inner: F,
    ) -> Result<(), Error<E>>
    where
        F: FnOnce(&mut Self, &[TypeInstance]) -> Result<(), Error<E>>,
    {
        let elements = std::iter::repeat_with(|| self.create_inference_variable_type_instance().t)
            .take(tuple_size)
            .collect::<Vec<TypeInstanceExpr>>();
        let new_tuple_type_instance_expr = TypeInstanceExpr::tuple(elements.clone());
        self.unify(
            &tuple_want_type_instance.want_instance.t,
            &new_tuple_type_instance_expr,
        )?;
        let elements_as_instances = elements.into_iter().map(TypeInstance::new).collect::<Vec<_>>();
        inner(self, &elements_as_instances)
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
        TypeInstance::new(TypeInstanceExpr::Unit)
    }
}

/* TypeDecl instantiation and skolemization. Skolemization also creates a nested
scope and so operates via callbacks. */

impl Context {
    pub fn instantiate_type_decl(&mut self, type_decl: &TypeDecl) -> TypeInstance {
        let mut type_var_replacements: Vec<(TypeVarName, TypeInstanceExpr)> = Vec::new();
        TypeInstance::new(type_decl.type_expr.bind(&mut |ext| match ext {
            DeclExtension::Skolem(skolem_id) => TypeInstanceExpr::ext(MetaVar::Skolem(*skolem_id)),
            DeclExtension::TypeVar(type_var_name) => match type_var_replacements
                .iter()
                .find(|(tv_name, _)| tv_name == type_var_name)
            {
                Some((_, type_instance)) => type_instance.clone(),
                None => {
                    let inference_variable_type_instance =
                        self.create_inference_variable_type_instance();
                    type_var_replacements.push((
                        type_var_name.clone(),
                        inference_variable_type_instance.t.clone(),
                    ));
                    inference_variable_type_instance.t
                }
            },
        }))
    }

    fn skolemize_type_decl(
        &mut self,
        type_decl: &TypeDecl,
    ) -> (TypeInstance, Vec<ActiveTypeVarEntry>) {
        let mut type_var_entries: Vec<ActiveTypeVarEntry> = Vec::new();
        let type_instance_expr = type_decl.type_expr.map(&mut |ext| match ext {
            DeclExtension::Skolem(skolem_id) => MetaVar::Skolem(*skolem_id),
            DeclExtension::TypeVar(type_var_name) => match type_var_entries
                .iter()
                .find(|entry| entry.type_var_name == *type_var_name)
            {
                Some(entry) => MetaVar::Skolem(entry.skolem_id),
                None => {
                    let skolem_id = self.create_skolem_id(type_var_name.clone());
                    type_var_entries.push(ActiveTypeVarEntry::new(type_var_name, skolem_id));
                    MetaVar::Skolem(skolem_id)
                }
            },
        });
        (TypeInstance::new(type_instance_expr), type_var_entries)
    }

    pub fn with_skolemized_type_decl<E, F>(
        &mut self,
        type_decl: &TypeDecl,
        inner: F,
    ) -> Result<(), Error<E>>
    where
        F: FnOnce(&mut Self, &[ActiveTypeVarEntry], TypeInstance) -> Result<(), Error<E>>,
    {
        self.with_nested_scope(|inner_ctx| {
            let (skolemized_type_instance, variable_replacements) =
                inner_ctx.skolemize_type_decl(type_decl);
            inner(inner_ctx, &variable_replacements, skolemized_type_instance)
        })
    }
}

/* Global Type Decl support. Basically equivalent to the above. */

impl Context {
    pub fn instantiate_global_type_decl(
        &mut self,
        global_type_decl: &GlobalTypeDecl,
    ) -> TypeInstance {
        let mut type_var_replacements: Vec<(TypeVarName, MetaVar)> = Vec::new();
        let type_instance_expr = global_type_decl
            .type_expr()
            .map(&mut |type_var_name| match type_var_replacements
                .iter()
                .find(|(tv_name, _)| tv_name == type_var_name)
            {
                Some((_, inference_meta_var)) => inference_meta_var.clone(),
                None => {
                    let inference_meta_var = self.create_inference_variable_meta_var();
                    type_var_replacements.push((type_var_name.clone(), inference_meta_var.clone()));
                    inference_meta_var
                }
            });
        TypeInstance::new(type_instance_expr)
    }

    /* We can also import a GlobalTypeDecl as a lexical TypeDecl using a stack
    of active type variables to bind as many free type variables as possible. */

    pub fn import_global_type_decl_as_lexical_type_decl(
        &self,
        global_type_decl: &GlobalTypeDecl,
    ) -> TypeDecl {
        let type_decl_expr = global_type_decl
            .type_expr()
            .bind(
                &mut |type_var_name| match self.find_active_type_var_replacement(type_var_name) {
                    Some(replacement) => replacement,
                    None => TypeDeclExpr::type_var(type_var_name.clone()),
                },
            );
        TypeDecl::new(type_decl_expr)
    }
}

/* Basic type instance construction. */

impl Context {
    pub fn create_func_type_instance(
        &self,
        param_type_instance: TypeInstance,
        result_type_instance: TypeInstance,
    ) -> TypeInstance {
        TypeInstance::new(TypeInstanceExpr::func(param_type_instance.t, result_type_instance.t))
    }

    pub fn create_tuple_type_instance(&self, elements: Vec<TypeInstance>) -> TypeInstance {
        TypeInstance::new(TypeInstanceExpr::tuple(elements.into_iter().map(|e| e.t).collect::<Vec<_>>()))
    }
}

/* Pattern support */

impl Context {
    /* Split a type declaration over a pattern returning a mapping from pattern variable names
    to type declarations. */

    pub fn split_type_decl_over_pattern<E>(
        &mut self,
        type_decl: &TypeDecl,
        pattern: &crate::pattern::Pattern,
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
        type_decl_expr: &TypeDeclExpr,
        pattern: &crate::pattern::Pattern,
    ) -> Result<(), Error<E>> {
        use crate::pattern::Pattern as P;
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
            P::Unit => {
                use TypeDeclExpr as TDE;
                match type_decl_expr {
                    TDE::Unit => Ok(()),
                    TDE::Apply(_)
                    | TDE::Func(_)
                    | TDE::Ext(DeclExtension::Skolem(_))
                    | TDE::Ext(DeclExtension::TypeVar(_))
                    | TDE::Named(_)
                    | TDE::Tuple(_) => Err(Error::TypeDeclarationDoesNotMatchUnitPattern(
                        type_decl_expr.clone(),
                    )),
                }
            }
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
        type_decl_expr: &TypeDeclExpr,
    ) -> Result<Vec<TypeDeclExpr>, Error<E>> {
        use TypeDeclExpr as TDE;
        match type_decl_expr {
            TDE::Unit
            | TDE::Named(_)
            | TDE::Apply(_)
            | TDE::Func(_)
            | TDE::Ext(DeclExtension::TypeVar(_))
            | TDE::Ext(DeclExtension::Skolem(_)) => Err(
                Error::TypeDeclarationDoesNotMatchTuplePattern(type_decl_expr.clone()),
            ),
            TDE::Tuple(elements) => {
                if elements.len() == count {
                    Ok(elements.to_vec())
                } else {
                    Err(Error::TupleSizeMismatch(count, elements.len()))
                }
            }
        }
    }

    /* If we don't have a type declaraton, we can synthesize a type from the pattern itself. */

    pub fn infer_type_instance_and_bindings_for_pattern<E>(
        &mut self,
        pattern: &crate::pattern::Pattern,
    ) -> Result<(TypeInstance, Vec<(ValueName, TypeInstance)>), Error<E>> {
        let mut variable_instance_exprs = Vec::with_capacity(pattern.iter_vars().count());
        let type_instance_expr =
            self.do_infer_type_instance_expr_and_bindings_for_pattern(&mut variable_instance_exprs, pattern)?;
        let type_instance = TypeInstance::new(type_instance_expr);
        let variable_instances =
            variable_instance_exprs.into_iter().map(|(name,expr)| (name, TypeInstance::new(expr))).collect::<Vec<_>>();
        Ok((type_instance, variable_instances))
    }

    fn do_infer_type_instance_expr_and_bindings_for_pattern<E>(
        &mut self,
        variable_instance_exprs: &mut Vec<(ValueName, TypeInstanceExpr)>,
        pattern: &crate::pattern::Pattern,
    ) -> Result<TypeInstanceExpr, Error<E>> {
        use crate::pattern::Pattern as P;
        match pattern {
            P::Blank(_) => Ok(self.create_inference_variable_type_instance().t),
            P::Unit => Ok(self.unit_type_instance().t),
            P::Var(var_name) => {
                if variable_instance_exprs
                    .iter()
                    .find(|(bound_name, _)| bound_name == var_name)
                    .is_some()
                {
                    Err(Error::RepeatedVariableNameInPattern(var_name.clone()))
                } else {
                    let type_instance_expr = self.create_inference_variable_type_instance().t;
                    variable_instance_exprs.push((var_name.clone(), type_instance_expr.clone()));
                    Ok(type_instance_expr)
                }
            }
            P::Tuple(elements) => {
                let type_instance_exprs = elements
                    .iter()
                    .map(|e| {
                        self.do_infer_type_instance_expr_and_bindings_for_pattern(variable_instance_exprs, e)
                    })
                    .collect::<Result<Vec<_>, Error<E>>>()?;
                Ok(TypeInstanceExpr::tuple(type_instance_exprs))
            }
        }
    }
}
