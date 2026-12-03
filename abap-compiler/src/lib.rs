//! ABAP-Compiler: ABAP -> IR -> LLVM-Objektdatei -> EXE.

pub mod analyze;
pub mod ast;
pub mod codegen;
pub mod ddic;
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
pub mod types;
