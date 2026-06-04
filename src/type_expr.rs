/* We represent the common parts of type expressions using a functor. The syntactic form is kept
separate because it requires extensibility for semantically-irrelevant items like parentheses
and any other syntactic sugar we might want to add. We basically treat type variables as
a hook point that can be filled by other constructs like inference variables or skolems.  */

use crate::syntax::TypeName;
use std::rc::Rc;

#[derive(Debug, Clone)]
pub enum TypeExpr<X: Clone> {
    Ext(X),
    Unit,
    Named(TypeName),
    Tuple(Rc<[TypeExpr<X>]>),
    Func(Rc<Func<X>>),
    Apply(Rc<Apply<X>>),
}

#[derive(Debug, Clone)]
pub struct Func<X: Clone> {
    pub param: TypeExpr<X>,
    pub result: TypeExpr<X>,
}

#[derive(Debug, Clone)]
pub struct Apply<X: Clone> {
    pub constructor: TypeExpr<X>,
    pub arg: TypeExpr<X>,
}

impl<X: Clone> TypeExpr<X> {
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

    /* It's a functor! */

    pub fn map<Y: Clone, F>(&self, f: &mut F) -> TypeExpr<Y>
    where
        F: FnMut(&X) -> Y,
    {
        match self {
            Self::Ext(x) => TypeExpr::ext(f(x)),
            Self::Unit => TypeExpr::Unit,
            Self::Named(type_name) => TypeExpr::named(type_name),
            Self::Tuple(elements) => {
                let mapped_elements = elements
                    .iter()
                    .map(|element| element.map(f))
                    .collect::<Vec<TypeExpr<Y>>>();
                TypeExpr::tuple(mapped_elements)
            }
            Self::Func(func) => {
                let param = func.param.map(f);
                let result = func.result.map(f);
                TypeExpr::func(param, result)
            }
            Self::Apply(apply) => {
                let constructor = apply.constructor.map(f);
                let arg = apply.arg.map(f);
                TypeExpr::apply(constructor, arg)
            }
        }
    }

    /* We also provide a way to map to a result type so we can fail. */

    pub fn map_result<Y: Clone, F, E>(&self, f: &mut F) -> Result<TypeExpr<Y>, E>
    where
        F: FnMut(&X) -> Result<Y, E>,
    {
        match self {
            Self::Ext(x) => f(x).map(TypeExpr::ext),
            Self::Unit => Ok(TypeExpr::Unit),
            Self::Named(type_name) => Ok(TypeExpr::named(type_name)),
            Self::Tuple(elements) => elements
                .iter()
                .map(|element| element.map_result(f))
                .collect::<Result<Vec<TypeExpr<Y>>, E>>()
                .map(TypeExpr::tuple),
            Self::Func(func) => {
                let param = func.param.map_result(f)?;
                let result = func.result.map_result(f)?;
                Ok(TypeExpr::func(param, result))
            }
            Self::Apply(apply) => {
                let constructor = apply.constructor.map_result(f)?;
                let arg = apply.arg.map_result(f)?;
                Ok(TypeExpr::apply(constructor, arg))
            }
        }
    }

    /* And a version working with optional results. */

    pub fn map_option<Y: Clone, F>(&self, f: &mut F) -> Option<TypeExpr<Y>>
    where
        F: FnMut(&X) -> Option<Y>,
    {
        match self {
            Self::Ext(x) => f(x).map(TypeExpr::ext),
            Self::Unit => Some(TypeExpr::Unit),
            Self::Named(type_name) => Some(TypeExpr::named(type_name)),
            Self::Tuple(elements) => elements
                .iter()
                .map(|element| element.map_option(f))
                .collect::<Option<Vec<TypeExpr<Y>>>>()
                .map(TypeExpr::tuple),
            Self::Func(func) => {
                let param = func.param.map_option(f)?;
                let result = func.result.map_option(f)?;
                Some(TypeExpr::func(param, result))
            }
            Self::Apply(apply) => {
                let constructor = apply.constructor.map_option(f)?;
                let arg = apply.arg.map_option(f)?;
                Some(TypeExpr::apply(constructor, arg))
            }
        }
    }

    /* Check for a particular extension. */

    pub fn any<F>(&self, f: &F) -> bool
    where
        F: Fn(&X) -> bool,
    {
        use TypeExpr as TE;
        match self {
            TE::Ext(x) => f(x),
            TE::Unit => false,
            TE::Named(_) => false,
            TE::Tuple(elements) => elements.iter().any(|element| element.any(f)),
            TE::Func(fn_expr) => fn_expr.param.any(f) || fn_expr.result.any(f),
            TE::Apply(apply_expr) => apply_expr.constructor.any(f) || apply_expr.arg.any(f),
        }
    }
}
