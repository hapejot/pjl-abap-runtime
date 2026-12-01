//! ABAP-Parser: Tokenizer -> Statements -> Struktur (Klassen, Routinen, Blöcke).

pub mod declarations;
pub mod graph;
pub mod lexer;
pub mod outline;
pub mod parser;
pub mod requirements;

pub use declarations::{declarations, Declaration};
pub use lexer::{tokenize, Kind, Token};
pub use outline::outline;
pub use parser::{
    interface_marks, parse_l1, ClassDef, ClassKind, FunctionGroup, InterfaceMark, Item, Member,
    MemberKind, Method, MethodSig, ParseError, Program, Statement, TopItem, Visibility,
};
