#[derive(Clone)]
pub enum Never {}

impl Never {
    pub fn from_never<A>(&self) -> A {
        match *self {}
    }
}

impl std::fmt::Display for Never {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> Result<(), std::fmt::Error> {
        write!(f, "Never")
    }
}
impl std::fmt::Debug for Never {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> Result<(), std::fmt::Error> {
        write!(f, "Never")
    }
}
