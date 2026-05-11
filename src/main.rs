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
}
