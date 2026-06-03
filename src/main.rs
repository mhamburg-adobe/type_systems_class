mod checker;
mod import;
mod lambda;
mod names;
mod never;
mod parser;
mod syntax;
mod tokenizer;
mod type_expr;

use crate::lambda::TypeDecl;
use names::VarName;
use std::collections::HashMap;
use std::rc::Rc;

/* We maintain the definition environment as a dictionary that we can
grow as we process value definitions.   */

struct Env {
    globals: HashMap<names::VarName, Rc<TypeDecl>>,
}

impl import::EnvLookup for Env {
    fn lookup_global_value(&self, value_name: &VarName) -> Option<Rc<TypeDecl>> {
        self.globals.get(value_name).cloned()
    }
}

impl Env {
    fn new() -> Self {
        let globals = HashMap::new();
        Self { globals }
    }

    fn define_global_value(
        &mut self,
        value_name: &VarName,
        type_decl: TypeDecl,
    ) -> Result<(), Error> {
        use std::collections::hash_map::Entry;
        match self.globals.entry(value_name.clone()) {
            Entry::Occupied(_) => Err(Error::AttemptToRedefine(value_name.clone())),
            Entry::Vacant(entry) => {
                entry.insert(Rc::from(type_decl));
                Ok(())
            }
        }
    }
}

enum Error {
    AttemptToRedefine(VarName),
    TypeInferenceIsNotYetImplemented(VarName),
    Import(import::Error),
}

impl std::fmt::Debug for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> Result<(), std::fmt::Error> {
        match self {
            Error::AttemptToRedefine(var_name) => write!(f, "Attempt to redefine: {:?}", var_name),
            Error::TypeInferenceIsNotYetImplemented(var_name) => {
                write!(f, "Type inference is not yet implemented: {:?}", var_name)
            }
            Error::Import(import_error) => write!(f, "Import Error: {:#?}", import_error),
        }
    }
}

const TEST_TEXT: &str = include_str!("test_text.txt");
fn main() {
    let mut tokens = Vec::new();
    let tokenizer_result = tokenizer::scan_tokens(TEST_TEXT, &mut tokens);
    println!("Tokenizer Result: {:#?}", tokenizer_result);
    println!("Tokens: {:#?}", tokens);
    let parser_result = parser::parse_doc(&tokens[..]);
    println!("Parser Result: {:#?}", parser_result);
    if let Ok(doc) = parser_result {
        let mut env = Env::new();
        for statement in doc.statements.iter() {
            use syntax::Statement;
            match statement {
                Statement::TypeDecl {
                    type_name,
                    opt_type_params,
                    opt_type_kind,
                    opt_type_def,
                } => (),
                Statement::ValueDecl {
                    value_name,
                    value_decl_case,
                } => match process_value_decl(&mut env, value_name, value_decl_case) {
                    Ok(()) => println!("Defined: {:#?}", value_name),
                    Err(err) => println!("Failed: {:#?} -- {:#?}", value_name, err),
                },
            }
        }
    }
}

fn process_value_decl(
    env: &mut Env,
    value_name: &VarName,
    value_decl_case: &syntax::ValueDeclCase,
) -> Result<(), Error> {
    use syntax::ValueDeclCase as VDC;
    match value_decl_case {
        VDC::DefOnly { .. } => Err(Error::TypeInferenceIsNotYetImplemented(value_name.clone())),
        VDC::TypeOnly { type_expr } => {
            let type_decl = import::import_type_decl(env, type_expr).map_err(Error::Import)?;
            env.define_global_value(value_name, type_decl)
        }
        VDC::TypeAndDef {
            type_expr,
            def_expr,
        } => {
            let type_decl = import::import_type_decl(env, type_expr).map_err(Error::Import)?;
            let def_expr = import::import_expr(env, def_expr).map_err(Error::Import)?;
            let r = checker::check_value_definition(value_name, Some(&type_decl), &def_expr);
            env.define_global_value(value_name, type_decl)
        }
    }
}
