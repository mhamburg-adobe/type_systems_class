/* We represent the common parts of type expressions using a functor. The syntactic form is kept
separate because it requires extensibility for semantically-irrelevant items like parentheses
and any other syntactic sugar we might want to add. We basically treat type variables as
a hook point that can be filled by other constructs like inference variables or skolems.  */

use crate::names::TypeName;
use crate::never::Never;
use std::rc::Rc;

#[derive(Debug, Clone)]
pub enum TypeExpr<TV: Clone, X: Clone> {
    TypeVar(TV),
    Ext(X),
    Unit,
    Named(TypeName),
    Tuple(Rc<[TypeExpr<TV, X>]>),
    Func(Rc<Func<TV, X>>),
    Apply(Rc<Apply<TV, X>>),
}

#[derive(Debug, Clone)]
pub struct Func<TV: Clone, X: Clone> {
    pub param: TypeExpr<TV, X>,
    pub result: TypeExpr<TV, X>,
}

#[derive(Debug, Clone)]
pub struct Apply<TV: Clone, X: Clone> {
    pub constructor: TypeExpr<TV, X>,
    pub arg: TypeExpr<TV, X>,
}

impl<TV: Clone, X: Clone> TypeExpr<TV, X> {
    pub fn type_var(tv: TV) -> Self {
        Self::TypeVar(tv)
    }

    pub fn ext(x: X) -> Self {
        Self::Ext(x)
    }

    pub fn unit() -> Self {
        Self::Unit
    }

    pub fn named(type_name: &TypeName) -> Self {
        Self::Named(type_name.clone())
    }

    pub fn tuple(element_types: Vec<Self>) -> Self {
        Self::tuple_from_rc(element_types.into())
    }

    pub fn tuple_from_rc(rc_elements: Rc<[Self]>) -> Self {
        Self::Tuple(rc_elements)
    }

    pub fn func(param: Self, result: Self) -> Self {
        Self::Func(Func { param, result }.into())
    }

    pub fn apply(constructor: Self, arg: Self) -> Self {
        Self::Apply(Apply { constructor, arg }.into())
    }

    /* It's a monad! */

    pub fn bind_type_vars<TV2: Clone, F>(&self, f: &mut F) -> TypeExpr<TV2, X>
    where
        F: FnMut(&TV) -> TypeExpr<TV2, X>,
    {
        match self {
            Self::TypeVar(tv) => f(tv),
            Self::Ext(x) => TypeExpr::ext(x.clone()),
            Self::Unit => TypeExpr::Unit,
            Self::Named(type_name) => TypeExpr::named(type_name),
            Self::Tuple(elements) => {
                let mapped_elements = elements
                    .iter()
                    .map(|element| element.bind_type_vars(f))
                    .collect::<Vec<TypeExpr<TV2, X>>>();
                TypeExpr::tuple(mapped_elements)
            }
            Self::Func(func) => {
                let param = func.param.bind_type_vars(f);
                let result = func.result.bind_type_vars(f);
                TypeExpr::func(param, result)
            }
            Self::Apply(apply) => {
                let constructor = apply.constructor.bind_type_vars(f);
                let arg = apply.arg.bind_type_vars(f);
                TypeExpr::apply(constructor, arg)
            }
        }
    }

    /* In two ways! */

    pub fn bind_extensions<X2: Clone, F>(&self, f: &mut F) -> TypeExpr<TV, X2>
    where
        F: FnMut(&X) -> TypeExpr<TV, X2>,
    {
        match self {
            Self::TypeVar(tv) => TypeExpr::type_var(tv.clone()),
            Self::Ext(x) => f(x),
            Self::Unit => TypeExpr::Unit,
            Self::Named(type_name) => TypeExpr::named(type_name),
            Self::Tuple(elements) => {
                let mapped_elements = elements
                    .iter()
                    .map(|element| element.bind_extensions(f))
                    .collect::<Vec<TypeExpr<TV, X2>>>();
                TypeExpr::tuple(mapped_elements)
            }
            Self::Func(func) => {
                let param = func.param.bind_extensions(f);
                let result = func.result.bind_extensions(f);
                TypeExpr::func(param, result)
            }
            Self::Apply(apply) => {
                let constructor = apply.constructor.bind_extensions(f);
                let arg = apply.arg.bind_extensions(f);
                TypeExpr::apply(constructor, arg)
            }
        }
    }

    /* Does the type expression lack type variables? Private. We actually use this in the next
    function to decide whether to strip type variables. */

    fn is_without_type_variables(&self) -> bool {
        match self {
            Self::TypeVar(_) => false,
            Self::Ext(_) => true,
            Self::Named(_) => true,
            Self::Unit => true,
            Self::Func(fn_expr) => {
                fn_expr.param.is_without_type_variables()
                    && fn_expr.result.is_without_type_variables()
            }
            Self::Apply(apply_expr) => {
                apply_expr.constructor.is_without_type_variables()
                    && apply_expr.arg.is_without_type_variables()
            }
            Self::Tuple(elements) => elements
                .iter()
                .all(|element| element.is_without_type_variables()),
        }
    }

    /* THe following executes much the same logic as the is_without test but actually
    generates a new type expression. */

    fn rewrite_without_type_variables(&self) -> Option<TypeExpr<Never, X>> {
        match self {
            Self::TypeVar(_) => None,
            Self::Ext(e) => Some(TypeExpr::ext(e.clone())),
            Self::Named(name) => Some(TypeExpr::Named(name.clone())),
            Self::Unit => Some(TypeExpr::unit()),
            Self::Func(fn_expr) => {
                let param = fn_expr.param.rewrite_without_type_variables()?;
                let result = fn_expr.result.rewrite_without_type_variables()?;
                Some(TypeExpr::func(param, result))
            }
            Self::Apply(apply_expr) => {
                let constructor = apply_expr.constructor.rewrite_without_type_variables()?;
                let arg = apply_expr.arg.rewrite_without_type_variables()?;
                Some(TypeExpr::apply(constructor, arg))
            }
            Self::Tuple(elements) => {
                let mapped_elements = elements
                    .iter()
                    .map(|element| element.rewrite_without_type_variables())
                    .collect::<Option<Vec<TypeExpr<Never, X>>>>()?;
                Some(TypeExpr::tuple(mapped_elements))
            }
        }
    }

    /* If no type variables appear within the expression, then we can convert to a form
    that represents these with the Never type. This can allow future code to recognize that
    it does not need to worry about type variables.  */

    pub fn without_type_vars(&self) -> Option<TypeExpr<Never, X>> {
        if self.is_without_type_variables() {
            self.rewrite_without_type_variables()
        } else {
            None
        }
    }
}

impl<TV: Clone> TypeExpr<TV, Never> {
    pub fn extend<X: Clone>(&self) -> TypeExpr<TV, X> {
        self.bind_extensions(&mut |x| match *x {})
    }

    /* We also introduce a case for mapping type variables to extensions when we
    have no extensions. */

    pub fn extend_and_bind_type_vars<TV2: Clone, X: Clone, F>(&self, f: &mut F) -> TypeExpr<TV2, X>
    where
        F: FnMut(&TV) -> TypeExpr<TV2, X>,
    {
        match self {
            Self::TypeVar(tv) => f(tv),
            Self::Ext(never) => match *never {},
            Self::Unit => TypeExpr::Unit,
            Self::Named(type_name) => TypeExpr::named(type_name),
            Self::Tuple(elements) => {
                let mapped_elements = elements
                    .iter()
                    .map(|element| element.extend_and_bind_type_vars(f))
                    .collect::<Vec<TypeExpr<TV2, X>>>();
                TypeExpr::tuple(mapped_elements)
            }
            Self::Func(func) => {
                let param = func.param.extend_and_bind_type_vars(f);
                let result = func.result.extend_and_bind_type_vars(f);
                TypeExpr::func(param, result)
            }
            Self::Apply(apply) => {
                let constructor = apply.constructor.extend_and_bind_type_vars(f);
                let arg = apply.arg.extend_and_bind_type_vars(f);
                TypeExpr::apply(constructor, arg)
            }
        }
    }
}
