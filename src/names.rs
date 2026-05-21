/* Names are basically just immutable strings. A real compiler might decide it was worth interning them. */

use std::rc::Rc;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Name(pub Rc<str>);

impl Name {
    pub fn new(text: &str) -> Self {
        Self(text.into())
    }
}

/* Specific types of names. We might want to add phantoms to make these distinct. */

pub type VarName = Name;
pub type TypeVarName = Name;
pub type TypeName = Name;
