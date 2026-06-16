mod checker;
mod display;
mod global_type_decl;
mod import;
mod lambda;
mod names;
mod never;
mod syntax;
mod tokenizer;
mod type_expr;
mod type_logic;

use crate::global_type_decl::GlobalTypeDecl;
use std::collections::HashMap;
use std::rc::Rc;
use syntax::ValueName;

/* We maintain the definition environment as a dictionary that we can
grow as we process value definitions.   */

struct Env {
    globals: HashMap<ValueName, Rc<GlobalTypeDecl>>,
}

impl import::EnvLookup for Env {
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
    Import(import::Error),
    Checker(checker::Error),
}

impl std::fmt::Debug for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> Result<(), std::fmt::Error> {
        match self {
            Error::AttemptToRedefine(var_name) => write!(f, "Attempt to redefine: {:?}", var_name),
            Error::Import(import_error) => write!(f, "Import Error: {:#?}", import_error),
            Error::Checker(checker_error) => write!(f, "Checker Error: {:#?}", checker_error),
        }
    }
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
                    type_name,
                    opt_type_params,
                    opt_type_kind,
                    opt_type_def,
                } => (),
                Statement::ValueDecl {
                    value_name,
                    value_decl_case,
                } => match process_value_decl(&mut env, value_name, value_decl_case) {
                    Ok(type_decl) => {
                        println!("def {}: {}", value_name, type_decl.type_expr())
                    }
                    Err(err) => println!("Failed: {} -- {:#?}", value_name, err),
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
    match value_decl_case {
        VDC::DefOnly { def_expr } => {
            let def_expr =
                import::import_global_expr(env, value_name, def_expr).map_err(Error::Import)?;
            let type_decl = checker::check_value_definition(value_name, None, &def_expr)
                .map_err(Error::Checker)?;
            env.define_global_value(value_name, type_decl.clone())?;
            Ok(type_decl)
        }
        VDC::TypeOnly { type_expr } => {
            let type_decl = import::import_type_decl(env, type_expr).map_err(Error::Import)?;
            env.define_global_value(value_name, type_decl.clone())?;
            Ok(type_decl)
        }
        VDC::TypeAndDef {
            type_expr,
            def_expr,
        } => {
            let def_type_decl = import::import_type_decl(env, type_expr).map_err(Error::Import)?;
            let def_expr =
                import::import_global_expr(env, value_name, def_expr).map_err(Error::Import)?;
            let r_type_decl =
                checker::check_value_definition(value_name, Some(&def_type_decl), &def_expr)
                    .map_err(Error::Checker)?;
            env.define_global_value(value_name, r_type_decl.clone())?;
            Ok(r_type_decl)
        }
    }
}
