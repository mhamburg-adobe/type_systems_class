/* Patterns are very simple minded right now. We have leaf elements naming values (or choosing not to name them)
and we have unit, single elements, or tuples. In particular, they do not support nesting. A fuller version
would support such nesting and also things like constructor names, but for pedagogical purposes this is enough
to work through the logic. */

use crate::names::{ValueName};

#[derive(Debug, Clone)]
pub enum PatternElement {
    Blank(ValueName),
    Var(ValueName),
}

impl PatternElement {
    pub fn blank(value_name: ValueName) -> Self {
        Self::Blank(value_name)
    }

    pub fn var(value_name: ValueName) -> Self {
        Self::Var(value_name)
    }
}

#[derive(Debug, Clone)]
pub enum Pattern {
    Unit,
    Simple(PatternElement),
    Tuple(Box<[PatternElement]>),
}

impl Pattern {
    pub fn unit() -> Self {
        Self::Unit
    }

    pub fn simple(element: PatternElement) -> Self {
        Self::Simple(element)
    }

    pub fn tuple(elements: Vec<PatternElement>) -> Self {
        Self::Tuple(elements.into())
    }
}
