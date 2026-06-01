/* Names are basically just immutable strings. A real compiler might decide it was worth interning them. */

use std::rc::Rc;

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Name(pub Rc<str>);

impl Name {
    pub fn new(text: &str) -> Self {
        Self(text.into())
    }

    pub fn is(&self, rhs: &str) -> bool {
        let Name(rep) = self;
        let s = rep.as_ref();
        s == rhs
    }
}

impl std::fmt::Debug for Name {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> Result<(), std::fmt::Error> {
        write!(f, "{}", self.0)
    }
}

/* Specific types of names. We might want to add phantoms to make these distinct. */

pub type VarName = Name;
pub type TypeVarName = Name;
pub type TypeName = Name;
