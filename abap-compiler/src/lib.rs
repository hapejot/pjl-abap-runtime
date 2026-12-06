//! ABAP-Compiler: ABAP -> IR -> LLVM-Objektdatei -> EXE.

pub mod analyze;
pub mod ast;
pub mod codegen;
// DDIC-Leser und Typ-Katalog liegen in abap-rt (FR-031, FR-030 Stufe 3b). Der Compiler nutzt sie von dort.
pub use abap_rt::ddic;
pub mod ddicfetch;
pub mod dynpro;
pub mod fugr_xml;
pub mod inspect;
pub mod library;
pub mod lower;
pub mod project;
pub mod rfc;
pub mod sqlcheck;
pub mod symbols;
pub use abap_rt::types;
pub mod acceptance;
pub mod typetable;
