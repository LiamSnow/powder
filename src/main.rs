use crate::parser::Parser;
use ariadne::Source;
use bumpalo::Bump;
use std::env;
use std::fs;

pub mod lexer;
pub mod parser;

fn main() {
    let args: Vec<String> = env::args().collect();

    if args.len() != 2 {
        eprintln!("Usage: {} <filename.pow>", args[0]);
        std::process::exit(1);
    }

    let filename = &args[1];
    let source = match fs::read_to_string(filename) {
        Ok(src) => src,
        Err(e) => {
            eprintln!("Error reading file {}: {}", filename, e);
            std::process::exit(1);
        }
    };

    let arena = Bump::new();
    let parser = Parser::new(filename, &source, &arena);

    match parser.parse() {
        Ok(ast) => {
            println!("Parsed successfully!");
            println!("{:#?}", ast);
        }
        Err(reports) => {
            for report in reports {
                report
                    .print((filename.as_str(), Source::from(&source)))
                    .unwrap();
            }
            std::process::exit(1);
        }
    }
}
