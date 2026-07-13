/* Patterns are very simple minded right now. We have leaf elements naming values (or choosing not to name them)
and we have unit, single elements, or tuples. In particular, they do not support nesting. A fuller version
would support such nesting and also things like constructor names, but for pedagogical purposes this is enough
to work through the logic. */

use crate::names::ValueName;

#[derive(Debug, Clone)]
pub enum Pattern {
    Unit,
    Blank(ValueName),
    Var(ValueName),
    Tuple(Box<[Pattern]>),
}

impl Pattern {
    pub fn unit() -> Self {
        Self::Unit
    }

    pub fn blank(value_name: ValueName) -> Self {
        Self::Blank(value_name)
    }

    pub fn var(value_name: ValueName) -> Self {
        Self::Var(value_name)
    }

    pub fn tuple(elements: Vec<Pattern>) -> Self {
        Self::Tuple(elements.into())
    }
}
