mod checker;
mod expr;
mod global_type_decl;
mod names;
mod never;
mod normalize;
mod pattern;
mod syntax;
mod tokenizer;
mod type_expr;
mod type_logic;
mod utils;

use crate::global_type_decl::GlobalTypeDecl;
use names::ValueName;
use std::collections::HashMap;
use std::rc::Rc;

/* We maintain the definition environment as a dictionary that we can
grow as we process value definitions.   */

struct Env {
    globals: HashMap<ValueName, Rc<GlobalTypeDecl>>,
}

impl checker::EnvLookup for Env {
    fn lookup_global_value(&self, global_name: &ValueName) -> Option<Rc<GlobalTypeDecl>> {
        self.globals.get(global_name).cloned()
    }
}

impl Env {
    fn new() -> Self {
        let globals = HashMap::new();
        Self { globals }
    }

    fn define_global_value(
        &mut self,
        value_name: &ValueName,
        type_decl: GlobalTypeDecl,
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
    AttemptToRedefine(ValueName),
    Checker(checker::Error),
}

const TEST_TEXT: &str = include_str!("test_text.txt");
fn main() {
    let mut tokens = Vec::new();
    let tokenizer_result = tokenizer::scan_tokens(TEST_TEXT, &mut tokens);
    println!("Tokenizer Result: {:#?}", tokenizer_result);
    println!("Tokens: {:#?}", tokens);
    let parser_result = syntax::parse_doc(&tokens[..]);
    println!("Parser Result: {:#?}", parser_result);
    if let Ok(doc) = parser_result {
        let mut env = Env::new();
        for statement in doc.statements.iter() {
            use syntax::Statement;
            match statement {
                Statement::TypeDecl {
                    type_name: _,
                    opt_type_params: _,
                    opt_type_kind: _,
                    opt_type_def: _,
                } => (),
                Statement::ValueDecl {
                    value_name,
                    value_decl_case,
                } => match process_value_decl(&mut env, value_name, value_decl_case) {
                    Ok(type_decl) => {
                        println!("def {}: {}", value_name, type_decl.type_expr())
                    }
                    Err(err) => println!("Failed: {} -- {}", value_name, err),
                },
            }
        }
    }
}

fn process_value_decl(
    env: &mut Env,
    value_name: &ValueName,
    value_decl_case: &syntax::ValueDeclCase,
) -> Result<GlobalTypeDecl, Error> {
    use syntax::ValueDeclCase as VDC;
    let result_type_decl = match value_decl_case {
        VDC::DefOnly { def_expr } => {
            let def_expr = normalize::import_global_expr(def_expr);
            checker::check_value_definition(env, value_name, None, &def_expr)
                .map_err(Error::Checker)
        }
        VDC::TypeOnly { type_expr } => Ok(normalize::import_type_decl(type_expr)),
        VDC::TypeAndDef {
            type_expr,
            def_expr,
        } => {
            let def_type_decl = normalize::import_type_decl(type_expr);
            let def_expr = normalize::import_global_expr(def_expr);
            checker::check_value_definition(env, value_name, Some(&def_type_decl), &def_expr)
                .map_err(Error::Checker)
        }
    }?;
    env.define_global_value(value_name, result_type_decl.clone())?;
    Ok(result_type_decl)
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> Result<(), std::fmt::Error> {
        match self {
            Error::AttemptToRedefine(value_name) => write!(f, "Attempt to redefine {}", value_name),
            Error::Checker(checker_error) => write!(f, "{}", checker_error),
        }
    }
}
