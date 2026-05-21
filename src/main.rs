mod import;
mod lambda;
mod names;
mod parser;
mod syntax;
mod tokenizer;

const TEST_TEXT: &str = include_str!("test_text.txt");
fn main() {
    let mut tokens = Vec::new();
    let tokenizer_result = tokenizer::scan_tokens(TEST_TEXT, &mut tokens);
    println!("Tokenizer Result: {:#?}", tokenizer_result);
    println!("Tokens: {:#?}", tokens);
    let parser_result = parser::parse_doc(&tokens[..]);
    println!("Parser Result: {:#?}", parser_result);
    if let Ok(doc) = parser_result {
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
                    println!("{:#?} = {:#?}", value_name, import::import_expr(def_expr));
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
