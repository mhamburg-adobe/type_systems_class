mod checker;
mod expr;
mod global_type_decl;
mod import;
mod names;
mod pattern;
mod syntax;
mod tokenizer;
mod type_expr;
mod type_logic;

use crate::global_type_decl::GlobalTypeDecl;
use names::ValueName;
use std::collections::HashMap;
use std::rc::Rc;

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
            let def_expr =
                import::import_global_expr(env, value_name, def_expr).map_err(Error::Import)?;
            checker::check_value_definition(value_name, None, &def_expr).map_err(Error::Checker)
        }
        VDC::TypeOnly { type_expr } => {
            import::import_type_decl(env, type_expr).map_err(Error::Import)
        }
        VDC::TypeAndDef {
            type_expr,
            def_expr,
        } => {
            let def_type_decl = import::import_type_decl(env, type_expr).map_err(Error::Import)?;
            let def_expr =
                import::import_global_expr(env, value_name, def_expr).map_err(Error::Import)?;
            checker::check_value_definition(value_name, Some(&def_type_decl), &def_expr)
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
            Error::Checker(checker::Error::CyclicResolution) => write!(f, "Cyclic type resolution"),
            Error::Checker(checker::Error::SkolemEscape(skolem_index, type_var_name)) => write!(
                f,
                "Insufficient polymorphsm. The rigid type (skolem) {}:{} escaped its context.",
                type_var_name, skolem_index
            ),
            Error::Checker(checker::Error::NotATupleDeclaration(type_decl)) => {
                write!(f, "{} does not declare a tuple.", type_decl)
            }
            Error::Checker(checker::Error::TupleSizeMismatch(size_a, size_b)) => write!(
                f,
                "Could not unify tuples of sizes {} and {}.",
                size_a, size_b
            ),
            Error::Checker(checker::Error::TypeNameMismatch(type_name_a, type_name_b)) => write!(
                f,
                "Could not unify types with names {} and {}.",
                type_name_a, type_name_b
            ),
            Error::Checker(checker::Error::SkolemMismatch(
                skolem_index_a,
                skolem_type_var_name_a,
                skolem_index_b,
                skolem_type_var_name_b,
            )) => write!(
                f,
                "Could not unify the rigid types (skolems) with {}:{} and {}:{}.",
                skolem_type_var_name_a, skolem_index_a, skolem_type_var_name_b, skolem_index_b
            ),
            Error::Checker(checker::Error::TypeMismatch(type_instance_a, type_instance_b)) => {
                write!(
                    f,
                    "Could not unify the types {:#?} and {:#?}.",
                    type_instance_a, type_instance_b
                )
            }
            Error::Checker(checker::Error::Ext(checker::ErrorExt::IllegalRecursion(
                value_name,
            ))) => write!(f, "Illegal recursive definition for {}", value_name),
            Error::Checker(checker::Error::Ext(checker::ErrorExt::Internal(
                checker::InternalError::VariableNotFound(var_name),
            ))) => write!(
                f,
                "(Internal Error) No defintion was found for local name {}",
                var_name
            ),
            Error::Import(import::Error::LambdasMustHaveParameters) => {
                write!(f, "Lambdas must have parameters")
            }
            Error::Import(import::Error::UndefinedVariable(var_name)) => {
                write!(f, "No definition was found for {}", var_name)
            }
            Error::Checker(checker::Error::Ext(
                checker::ErrorExt::RepeatedVariableNameInTuple(var_name),
            )) => write!(
                f,
                "The variable {} appears multiple times within the tuple",
                var_name
            ),
            Error::Checker(checker::Error::Ext(checker::ErrorExt::LetUnitIsNonSensical)) => {
                write!(f, "let () is non-sensical because it defines no variables")
            }
            Error::Checker(checker::Error::Ext(
                checker::ErrorExt::LetThatDoesNotDefineVariablesIsNotUseful,
            )) => {
                write!(f, "let that does not define variables is not useful")
            }
            Error::Import(import::Error::NestedTuplesNotAllowedInLetTuple) => {
                write!(f, "Nested tuples are not allowed in let statements")
            }
            Error::Import(import::Error::UnitNotAllowedInLetTuple) => {
                write!(f, "Unit is not allowed in let tuples")
            }
            Error::Checker(checker::Error::InternalErrorUnresolvedAlreadyResolved) => write!(
                f,
                "Internal Error: We failed to prevent multiple resolutions of a type inference variable"
            ),
        }
    }
}
