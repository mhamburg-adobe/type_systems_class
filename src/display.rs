// A module for displaying types without needing to put the code in the defining module.
pub struct Display<'a, T>(&'a T);

impl<'a, X: Clone + std::fmt::Display> std::fmt::Display
    for Display<'a, crate::type_expr::TypeExpr<X>>
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> Result<(), std::fmt::Error> {
        use crate::type_expr::TypeExpr as TE;
        match &self.0 {
            TE::Unit => write!(f, "()"),
            TE::Named(type_name) => write!(f, "{}", type_name.get_text()),
            TE::Ext(x) => write!(f, "{}", x),
            TE::Tuple(elements) => {
                write!(f, "( ")?;
                let mut first = true;
                for element in elements.iter() {
                    if first {
                        write!(f, "{}", display(element))?;
                    } else {
                        write!(f, ", {}", display(element))?;
                    };
                    first = false;
                }
                write!(f, " )")
            }
            TE::Apply(apply) => {
                if matches!(apply.arg, TE::Func(_) | TE::Apply(_)) {
                    write!(
                        f,
                        "{} ({})",
                        display(&apply.constructor),
                        display(&apply.arg)
                    )
                } else {
                    write!(f, "{} {}", display(&apply.constructor), display(&apply.arg))
                }
            }
            TE::Func(func) => {
                if matches!(func.param, TE::Func(_)) {
                    write!(f, "({}) -> {}", display(&func.param), display(&func.result))
                } else {
                    write!(f, "{} -> {}", display(&func.param), display(&func.result))
                }
            }
        }
    }
}

pub fn display<T>(t: &T) -> Display<'_, T> {
    Display(t)
}
