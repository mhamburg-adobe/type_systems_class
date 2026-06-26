/* We represent the common parts of type expressions using a functor. The syntactic form is kept
separate because it requires extensibility for semantically-irrelevant items like parentheses
and any other syntactic sugar we might want to add. We basically treat type variables as
a hook point that can be filled by other constructs like inference variables or skolems.  */

use crate::names::{TypeName, TypeVarName};
use std::rc::Rc;

#[derive(Clone)]
pub enum TypeExpr<X: Clone> {
    Unit,
    Named(TypeName),
    TypeVar(TypeVarName),
    Tuple(Rc<[TypeExpr<X>]>),
    Func(Rc<Func<X>>),
    Apply(Rc<Apply<X>>),
    ForAll(Rc<ForAll<X>>),
    Ext(X),
}

#[derive(Clone)]
pub struct Func<X: Clone> {
    pub param: TypeExpr<X>,
    pub result: TypeExpr<X>,
}

#[derive(Clone)]
pub struct Apply<X: Clone> {
    pub constructor: TypeExpr<X>,
    pub arg: TypeExpr<X>,
}

#[derive(Clone)]
pub struct ForAll<X: Clone> {
    pub type_vars: Rc<[TypeVarName]>,
    pub sub_expr: TypeExpr<X>,
}

impl<X: Clone> TypeExpr<X> {
    pub fn ext(x: X) -> Self {
        Self::Ext(x)
    }

    pub fn unit() -> Self {
        Self::Unit
    }

    pub fn named(type_name: TypeName) -> Self {
        Self::Named(type_name)
    }

    pub fn type_var(type_var_name: TypeVarName) -> Self {
        Self::TypeVar(type_var_name)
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

    pub fn for_all(type_vars: &[TypeVarName], sub_expr: Self) -> Self {
        // FIXME? Trim down on type vars copying?
        Self::ForAll(
            ForAll {
                type_vars: type_vars.into(),
                sub_expr,
            }
            .into(),
        )
    }

    /* It's a monad! */

    pub fn bind<Y: Clone, F>(&self, f: &mut F) -> TypeExpr<Y>
    where
        F: FnMut(&X) -> TypeExpr<Y>,
    {
        match self {
            Self::Ext(x) => f(x),
            Self::Unit => TypeExpr::Unit,
            Self::Named(type_name) => TypeExpr::named(type_name.clone()),
            Self::TypeVar(type_name) => TypeExpr::type_var(type_name.clone()),
            Self::Tuple(elements) => {
                let mapped_elements = elements
                    .iter()
                    .map(|element| element.bind(f))
                    .collect::<Vec<TypeExpr<Y>>>();
                TypeExpr::tuple(mapped_elements)
            }
            Self::Func(func) => {
                let param = func.param.bind(f);
                let result = func.result.bind(f);
                TypeExpr::func(param, result)
            }
            Self::Apply(apply) => {
                let constructor = apply.constructor.bind(f);
                let arg = apply.arg.bind(f);
                TypeExpr::apply(constructor, arg)
            }
            Self::ForAll(for_all) => {
                let sub_expr = for_all.sub_expr.bind(f);
                TypeExpr::for_all(&for_all.type_vars, sub_expr)
            }
        }
    }

    /* It's a functor! */

    pub fn map<Y: Clone, F>(&self, f: &mut F) -> TypeExpr<Y>
    where
        F: FnMut(&X) -> Y,
    {
        self.bind(&mut |x| TypeExpr::ext(f(x)))
    }

    /* We also provide a way to bind or map to a result type so we can fail. */

    pub fn bind_result<Y: Clone, F, E>(&self, f: &mut F) -> Result<TypeExpr<Y>, E>
    where
        F: FnMut(&X) -> Result<TypeExpr<Y>, E>,
    {
        match self {
            Self::Ext(x) => f(x),
            Self::Unit => Ok(TypeExpr::Unit),
            Self::Named(type_name) => Ok(TypeExpr::named(type_name.clone())),
            Self::TypeVar(type_var_name) => Ok(TypeExpr::type_var(type_var_name.clone())),
            Self::Tuple(elements) => elements
                .iter()
                .map(|element| element.bind_result(f))
                .collect::<Result<Vec<TypeExpr<Y>>, E>>()
                .map(TypeExpr::tuple),
            Self::Func(func) => {
                let param = func.param.bind_result(f)?;
                let result = func.result.bind_result(f)?;
                Ok(TypeExpr::func(param, result))
            }
            Self::Apply(apply) => {
                let constructor = apply.constructor.bind_result(f)?;
                let arg = apply.arg.bind_result(f)?;
                Ok(TypeExpr::apply(constructor, arg))
            }
            Self::ForAll(for_all) => {
                let sub_expr = for_all.sub_expr.bind_result(f)?;
                Ok(TypeExpr::for_all(&for_all.type_vars, sub_expr))
            }
        }
    }

    pub fn map_result<Y: Clone, E, F>(&self, f: &mut F) -> Result<TypeExpr<Y>, E>
    where
        F: FnMut(&X) -> Result<Y, E>,
    {
        self.bind_result(&mut |x| f(x).map(TypeExpr::ext))
    }

    /* And a version working with optional results. (DEFERRED: This should be unifiable but the
    Rust APIs to do so are reportedly unstable.) */

    pub fn bind_option<Y: Clone, F>(&self, f: &mut F) -> Option<TypeExpr<Y>>
    where
        F: FnMut(&X) -> Option<TypeExpr<Y>>,
    {
        match self {
            Self::Ext(x) => f(x),
            Self::Unit => Some(TypeExpr::Unit),
            Self::Named(type_name) => Some(TypeExpr::named(type_name.clone())),
            Self::TypeVar(type_var_name) => Some(TypeExpr::type_var(type_var_name.clone())),
            Self::Tuple(elements) => elements
                .iter()
                .map(|element| element.bind_option(f))
                .collect::<Option<Vec<TypeExpr<Y>>>>()
                .map(TypeExpr::tuple),
            Self::Func(func) => {
                let param = func.param.bind_option(f)?;
                let result = func.result.bind_option(f)?;
                Some(TypeExpr::func(param, result))
            }
            Self::Apply(apply) => {
                let constructor = apply.constructor.bind_option(f)?;
                let arg = apply.arg.bind_option(f)?;
                Some(TypeExpr::apply(constructor, arg))
            }
            Self::ForAll(for_all) => {
                let sub_expr = for_all.sub_expr.bind_option(f)?;
                Some(TypeExpr::for_all(&for_all.type_vars, sub_expr))
            }
        }
    }

    pub fn map_option<Y: Clone, F>(&self, f: &mut F) -> Option<TypeExpr<Y>>
    where
        F: FnMut(&X) -> Option<Y>,
    {
        self.bind_option(&mut |x| f(x).map(TypeExpr::ext))
    }
}

/* Iterate the extensions */

pub struct IterExtensions<'a, X: Clone> {
    stack: Vec<&'a TypeExpr<X>>,
}

impl<'a, X: Clone> core::iter::Iterator for IterExtensions<'a, X> {
    type Item = &'a X;

    fn next(&mut self) -> Option<Self::Item> {
        while let Some(top_expr) = self.stack.pop() {
            use TypeExpr as TE;
            match top_expr {
                TE::Ext(x) => return Some(x),
                TE::Unit => (),
                TE::Named(_) => (),
                TE::TypeVar(_) => (),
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
                TE::ForAll(for_all_expr) => {
                    self.stack.push(&for_all_expr.sub_expr);
                }
            }
        }

        None
    }
}

impl<X: Clone> TypeExpr<X> {
    pub fn iter_extensions(&self) -> IterExtensions<'_, X> {
        IterExtensions { stack: vec![self] }
    }
}

/* Display */

impl<X: Clone + std::fmt::Display> std::fmt::Display for TypeExpr<X> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> Result<(), std::fmt::Error> {
        use crate::type_expr::TypeExpr as TE;
        match self {
            TE::Unit => write!(f, "()"),
            TE::Named(type_name) => write!(f, "{}", type_name.get_text()),
            TE::TypeVar(type_var_name) => write!(f, "{}", type_var_name.get_text()),
            TE::Ext(x) => write!(f, "{}", x),
            TE::Tuple(elements) => {
                write!(f, "( ")?;
                let mut first = true;
                for element in elements.iter() {
                    if first {
                        write!(f, "{}", element)?;
                    } else {
                        write!(f, ", {}", element)?;
                    };
                    first = false;
                }
                write!(f, " )")
            }
            TE::Apply(apply) => {
                if matches!(apply.arg, TE::Func(_) | TE::Apply(_) | TE::ForAll(_)) {
                    write!(f, "{} ({})", &apply.constructor, &apply.arg)
                } else {
                    write!(f, "{} {}", &apply.constructor, &apply.arg)
                }
            }
            TE::Func(func) => {
                if matches!(func.param, TE::Func(_) | TE::ForAll(_)) {
                    write!(f, "({}) -> {}", &func.param, &func.result)
                } else {
                    write!(f, "{} -> {}", &func.param, &func.result)
                }
            }
            TE::ForAll(for_all) => {
                write!(f, "forall")?;
                for type_var_name in for_all.type_vars.iter() {
                    write!(f, " {}", type_var_name)?;
                }
                write!(f, " . {}", for_all.sub_expr)
            }
        }
    }
}

impl<X: Clone + std::fmt::Debug> std::fmt::Debug for TypeExpr<X> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> Result<(), std::fmt::Error> {
        use crate::type_expr::TypeExpr as TE;
        match self {
            TE::Unit => write!(f, "()"),
            TE::Named(type_name) => write!(f, "{}", type_name.get_text()),
            TE::TypeVar(type_var_name) => write!(f, "{}", type_var_name.get_text()),
            TE::Ext(x) => write!(f, "{:#?}", x),
            TE::Tuple(elements) => {
                write!(f, "( ")?;
                let mut first = true;
                for element in elements.iter() {
                    if first {
                        write!(f, "{:#?}", element)?;
                    } else {
                        write!(f, ", {:#?}", element)?;
                    };
                    first = false;
                }
                write!(f, " )")
            }
            TE::Apply(apply) => {
                if matches!(apply.arg, TE::Func(_) | TE::Apply(_)) {
                    write!(f, "{:#?} ({:#?})", &apply.constructor, &apply.arg)
                } else {
                    write!(f, "{:#?} {:#?}", &apply.constructor, &apply.arg)
                }
            }
            TE::Func(func) => {
                if matches!(func.param, TE::Func(_)) {
                    write!(f, "({:#?}) -> {:#?}", &func.param, &func.result)
                } else {
                    write!(f, "{:#?} -> {:#?}", &func.param, &func.result)
                }
            }
            TE::ForAll(for_all) => {
                write!(f, "forall")?;
                for type_var_name in for_all.type_vars.iter() {
                    write!(f, " {:#?}", type_var_name)?;
                }
                write!(f, " . {:#?}", for_all.sub_expr)
            }
        }
    }
}
