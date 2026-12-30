mod lexer;

use openidea_plugin::injections::{Document, Injection, Injections};
use openidea_plugin::syntax::{Fold, Symbol, SyntaxProvider, Token};
use openidea_plugin::text;
use openidea_plugin::{Error, Invocation, Plugin, Range, register_plugin};

#[derive(Default)]
pub struct Mpx;

impl Plugin for Mpx {
    fn run_command(&mut self, id: &str, _ctx: &Invocation, _arg: Option<&str>) -> Result<Option<String>, Error> {
        Err(Error::NotFound(format!("unknown command {id}")))
    }
}

impl SyntaxProvider for Mpx {
    fn highlights(&mut self, _language: &str, source: &str) -> Vec<Token> {
        lexer::highlight_tokens(source)
    }

    fn outline(&mut self, _language: &str, source: &str) -> Vec<Symbol> {
        lexer::outline(source)
    }

    fn folding(&mut self, _language: &str, source: &str) -> Vec<Fold> {
        lexer::folding(source)
    }
}

impl Injections for Mpx {
    fn injections(&mut self, doc: &Document) -> Vec<Injection> {
        lexer::injection_ranges(&doc.text)
            .into_iter()
            .map(|(range, language)| Injection {
                range: Range::new(
                    text::position(&doc.text, range.start),
                    text::position(&doc.text, range.end),
                ),
                language: language.to_string(),
            })
            .collect()
    }
}

register_plugin!(Mpx, syntax, injections);
