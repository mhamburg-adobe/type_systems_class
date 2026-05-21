mod import;
mod lambda;
mod names;
mod parser;
mod syntax;
mod tokenizer;

use std::collections::HashMap;
use names::VarName;

/* We maintain the definition environment as a dictionary that we can
grow as we process value definitions.   */

struct Env {
    globals: HashMap<names::VarName, ()>
}

impl import::EnvLookup for Env {
    fn lookup_global_value(&self, value_name: &VarName) -> Option<()> {
        self.globals.get(value_name).copied()
    }
}

impl Env {
    fn new() -> Self {
        let globals = HashMap::new();
        Self { globals }
    }

    fn define_global_value(&mut self, value_name: &VarName) -> Result<(), Error> {
        use std::collections::hash_map::Entry;
        match self.globals.entry(value_name.clone()) {
            Entry::Occupied(_) => Err(Error::AttemptToRedefine(value_name.clone())),
            Entry::Vacant(entry) => { entry.insert(()); Ok(()) }
        }
    }
}

#[derive(Debug)]
enum Error {
    AttemptToRedefine(VarName)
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
            use syntax::ValueDeclCase;
            match statement {
                Statement::TypeDecl {
                    type_name,
                    opt_type_params,
                    opt_type_kind,
                    opt_type_def,
                } => (),
                Statement::ValueDecl {
                    value_name,
                    value_decl_case: ValueDeclCase::DefOnly { def_expr },
                } => {
                    match import::import_expr(&env, def_expr) {
                        Ok(imported_expr) => {
                            match env.define_global_value(value_name) {
                                Ok(()) => println!("{:#?} = {:#?}", value_name, imported_expr),
                                Err(error) => println!("{:#?} failed registration: {:#?}", value_name, error )
                            }
                        }
                        Err(error) => {
                            println!("{:#?} failed: {:#?}", value_name, error);
                        }
                    }
                }
                Statement::ValueDecl {
                    value_name,
                    value_decl_case: ValueDeclCase::TypeAndDef { .. },
                } => (),
                Statement::ValueDecl {
                    value_name,
                    value_decl_case: ValueDeclCase::TypeOnly { .. },
                } => (),
            }
        }
    }
}
