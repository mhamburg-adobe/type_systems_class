mod parser;
mod syntax;
mod tokenizer;

const TEST_TEXT: &str = include_str!("test_text.txt");
fn main() {
    let mut tokens = Vec::new();
    let result = tokenizer::scan_tokens(TEST_TEXT, &mut tokens);
    println!("Result: {:#?}", result);
    println!("Tokens: {:#?}", tokens);
}
