/* Names are basically just immutable strings. A real compiler might decide it was worth interning them.
We use phantom types to tag them. */

use std::rc::Rc;

/* Note that we will implement Clone, PartialEq, and Eq by deferring to self.0 -- i.e., the actual
text. */
pub struct Name<T>(pub Rc<str>, std::marker::PhantomData<T>);

impl<T> Name<T> {
    pub fn new(text: &str) -> Self {
        Self::new_from_rc(text.into())
    }

    pub fn new_from_rc(rc: Rc<str>) -> Self {
        Self(rc, std::marker::PhantomData)
    }

    pub fn get_text(&self) -> Rc<str> {
        self.0.clone()
    }

    pub fn is(&self, rhs: &str) -> bool {
        let Name(rep, _) = self;
        let s = rep.as_ref();
        s == rhs
    }
}

impl<T> Clone for Name<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone(), std::marker::PhantomData)
    }
}

impl<T> PartialEq for Name<T> {
    fn eq(&self, rhs: &Self) -> bool {
        self.0.eq(&rhs.0)
    }
}

impl<T> Eq for Name<T> {}

impl<T> std::fmt::Debug for Name<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> Result<(), std::fmt::Error> {
        write!(f, "{}", self.0)
    }
}

impl<T> std::fmt::Display for Name<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> Result<(), std::fmt::Error> {
        write!(f, "{}", self.0)
    }
}

impl<T> std::hash::Hash for Name<T> {
    fn hash<H>(&self, state: &mut H)
    where
        H: std::hash::Hasher,
    {
        self.0.hash(state)
    }
}

/* Specific types of names. We might want to add phantoms to make these distinct. */

pub type ValueName = Name<ValueNamePhantom>;
pub type TypeVarName = Name<TypeVarNamePhantom>;
pub type TypeName = Name<TypeNamePhantom>;

pub struct ValueNamePhantom {}

pub struct TypeVarNamePhantom {}

pub struct TypeNamePhantom {}
