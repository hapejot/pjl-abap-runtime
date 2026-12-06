//! Ausdrucks- und Bedingungs-AST sowie ihr Parser über die Tokens des ABAP-Parsers.

use crate::inspect::abap::{Kind, Token};
use tracing::debug;

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Int(i64),
    /// Zeichenkettenliteral (Inhalt ohne Anführungszeichen); Länge in Zeichen
    Lit(String),
    /// Byteliteral `X'...'` (FR-014): die Bytes in der Reihenfolge des Textes
    Bytes(Vec<u8>),
    Var(String),
    /// Attribut eines Objekts: `obj->attr` (auch `me->attr`)
    Attr {
        obj: String,
        attr: String,
    },
    /// Methodenaufruf im Ausdruck mit Rückgabewert: `obj->methode( p = a )`
    Call {
        recv: String,
        method: String,
        args: Vec<NamedArg>,
    },
    StaticCall {
        class: String,
        method: String,
        args: Vec<NamedArg>,
    },
    Lines(Box<Expr>),
    /// Verkettete Aufrufe wie `a->m( )->n( p = x )`: Basis und Schritte in Reihenfolge
    Chain {
        base: Box<Expr>,
        steps: Vec<ChainStep>,
    },
    Bool(Box<Cond>),
    StrLen(Box<Expr>),
    /// `xstrlen( x )`: Länge in Bytes (FR-014)
    XStrLen(Box<Expr>),
    DynamicSlice {
        name: String,
        off: Box<Expr>,
        len: Box<Expr>,
    },
    /// Teilfeld `name+off(len)` (Offset 0-basiert, wie in ABAP)
    Slice {
        name: String,
        off: usize,
        len: usize,
    },
    /// Verkettung mit `&&`
    Concat(Vec<Expr>),
    /// Verkettung wie CONCATENATE ... COMPRESSED: nachgestellte Leerzeichen der Operanden entfallen
    Compressed(Vec<Expr>),
    /// ABAP-String-Template mit gekennzeichneten Einbettungen
    Template(Vec<Expr>),
    Neg(Box<Expr>),
    Bin(BinOp, Box<Expr>, Box<Expr>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    /// `/`: bei `i` kaufmännisch gerundet (Projektfestlegung).
    Div,
    /// `DIV`: bei `i` ganzzahliger Quotient, Nachkommastellen werden abgeschnitten.
    IntDiv,
    Mod,
    BitAnd,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CmpOp {
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
}

/// Aktualparameter eines Methodenaufrufs. `name` ist der Formalparameter (None bei `meth( a )`),
/// `changing` das Schlüsselwort (None, wenn keines angegeben ist).
#[derive(Debug, Clone, PartialEq)]
pub struct NamedArg {
    pub name: Option<String>,
    pub changing: Option<bool>,
    pub expr: Expr,
}

/// Ein Schritt einer Verkettung: Methodenaufruf (`args` gesetzt) oder Attributzugriff (`None`).
#[derive(Debug, Clone, PartialEq)]
pub struct ChainStep {
    pub method: String,
    pub args: Option<Vec<NamedArg>>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Cond {
    Cmp(CmpOp, Expr, Expr),
    Initial(Expr),
    Assigned(Expr),
    Bound(Expr),
    Supplied,
    BitSet(Expr, Expr),
    BitClear(Expr, Expr),
    In(Expr, Expr),
    Truthy(Expr),
    Between(Expr, Expr, Expr),
    Pattern {
        value: Expr,
        pattern: Expr,
        negated: bool,
    },
    Contains {
        value: Expr,
        needle: Expr,
        negated: bool,
    },
    ContainsAny {
        value: Expr,
        chars: Expr,
        negated: bool,
    },
    ContainsOnly {
        value: Expr,
        chars: Expr,
        negated: bool,
    },
    And(Box<Cond>, Box<Cond>),
    Or(Box<Cond>, Box<Cond>),
    Not(Box<Cond>),
}

/// Fehler mit Zeilennummer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompileError {
    pub line: usize,
    pub message: String,
}

impl std::fmt::Display for CompileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Line {}: {}", self.line, self.message)
    }
}

pub fn err<T>(line: usize, msg: impl Into<String>) -> Result<T, CompileError> {
    Err(CompileError {
        line,
        message: msg.into(),
    })
}

/// Parst einen Ausdruck. Die gesamte Tokenfolge muss verbraucht werden.
pub fn parse_expr(toks: &[Token], line: usize) -> Result<Expr, CompileError> {
    let end = toks
        .iter()
        .position(|token| token.is_punct("#"))
        .unwrap_or(toks.len());
    let toks = &toks[..end];
    let mut p = Parser { toks, pos: 0, line };
    let e = p.concat()?;
    p.finish(toks)?;
    Ok(e)
}

/// Parst eine Bedingung (IF, ELSEIF, WHILE, CHECK). Die gesamte Tokenfolge muss verbraucht werden.
pub fn parse_cond(toks: &[Token], line: usize) -> Result<Cond, CompileError> {
    let end = toks
        .iter()
        .position(|token| token.is_punct("#"))
        .unwrap_or(toks.len());
    let toks = &toks[..end];
    let mut p = Parser { toks, pos: 0, line };
    let c = p.cond_or()?;
    p.finish(toks)?;
    Ok(c)
}

/// Inhalt eines Zeichenkettenliterals ohne Anführungszeichen; doppelte Quotes werden aufgelöst.
pub fn literal_content(text: &str) -> Option<String> {
    let quote = text.chars().next()?;
    if quote != '\'' && quote != '`' {
        return None;
    }

    let inner = text.get(1..text.len().checked_sub(1)?)?;
    Some(inner.replace(&format!("{quote}{quote}"), &quote.to_string()))
}

/// Bytes aus dem Text eines Byteliterals: Hexziffern in Paaren, Groß- und Kleinbuchstaben. Leerer Text ist ein
/// leeres Byteliteral. Ungerade Anzahl oder andere Zeichen ergeben `None`.
pub fn parse_hex_bytes(digits: &str) -> Option<Vec<u8>> {
    if !digits.len().is_multiple_of(2) || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    digits
        .as_bytes()
        .chunks(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok())
        .collect()
}

fn parse_template(text: &str, line: usize) -> Result<Expr, CompileError> {
    let Some(inner) = text
        .strip_prefix('|')
        .and_then(|value| value.strip_suffix('|'))
    else {
        return err(line, "String template incomplete");
    };
    let chars: Vec<char> = inner.chars().collect();
    let mut parts = Vec::new();
    let mut literal = String::new();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] == '\\' && index + 1 < chars.len() {
            index += 1;
            literal.push(chars[index]);
            index += 1;
            continue;
        }
        if chars[index] != '{' {
            literal.push(chars[index]);
            index += 1;
            continue;
        }
        if !literal.is_empty() {
            parts.push(Expr::Lit(std::mem::take(&mut literal)));
        }
        index += 1;
        let start = index;
        let mut depth = 1;
        while index < chars.len() && depth > 0 {
            match chars[index] {
                '{' => depth += 1,
                '}' => depth -= 1,
                _ => {}
            }
            index += 1;
        }
        if depth != 0 {
            return err(line, "String template: '}' missing");
        }
        let mut expression: String = chars[start..index - 1].iter().collect();
        if let Some(format) = expression
            .to_uppercase()
            .find(" TIMESTAMP")
            .or_else(|| expression.to_uppercase().find(" DATE"))
            .or_else(|| expression.to_uppercase().find(" TIME"))
            .or_else(|| expression.to_uppercase().find(" ALPHA"))
            .or_else(|| expression.to_uppercase().find(" DECIMALS"))
            .or_else(|| expression.to_uppercase().find(" NUMBER"))
        {
            expression.truncate(format);
        }
        let tokens = crate::inspect::abap::tokenize(&expression);
        parts.push(parse_expr(&tokens, line)?);
    }
    if !literal.is_empty() || parts.is_empty() {
        parts.push(Expr::Lit(literal));
    }
    if parts.len() == 1 {
        Ok(parts.pop().unwrap())
    } else {
        Ok(Expr::Template(parts))
    }
}

struct Parser<'a> {
    toks: &'a [Token],
    pos: usize,
    line: usize,
}

/// Eingebaute Funktionen, deren Klammer ohne Leerzeichen trotzdem ein Aufruf ist.
fn is_builtin_function(name: &str) -> bool {
    ["boolc", "strlen", "xstrlen", "lines"]
        .iter()
        .any(|builtin| name.eq_ignore_ascii_case(builtin))
}

fn simple_slice_expr(token: &Token, line: usize) -> Result<Expr, CompileError> {
    if token.is_punct("*") {
        return Ok(Expr::Int(-1));
    }
    match token.kind {
        Kind::Word if token.text.chars().all(|c| c.is_ascii_digit()) => token
            .text
            .parse::<i64>()
            .map(Expr::Int)
            .or_else(|_| err(line, "Substring index too large")),
        Kind::Word => Ok(Expr::Var(token.text.to_lowercase())),
        _ => err(line, "Substring index must be a number or field"),
    }
}

impl Parser<'_> {
    fn peek(&self) -> Option<&Token> {
        self.toks.get(self.pos)
    }

    fn peek_at(&self, offset: usize) -> Option<&Token> {
        self.toks.get(self.pos + offset)
    }

    /// Ist `name(len)` ein Teilfeld? Die Klammer steht direkt hinter `name`, und der Inhalt
    /// direkt hinter `(`. Ein Methodenaufruf schreibt `meth( len )` mit Leerzeichen nach `(`,
    /// `meth( )` ohne Argumente ebenso.
    fn is_slice_paren(&self, name: &Token) -> bool {
        let (Some(open), Some(first)) = (self.peek(), self.peek_at(1)) else {
            return false;
        };
        open.is_punct("(")
            && open.line == name.line
            && open.col == name.col + name.text.chars().count()
            && first.line == open.line
            && first.col == open.col + 1
            && !first.is_punct(")")
    }

    fn finish(&self, toks: &[Token]) -> Result<(), CompileError> {
        if self.pos != toks.len() {
            debug!("statement is not finished: {:?}", toks);
            return err(
                self.line,
                format!("unexpected token '{}'", toks[self.pos].text),
            );
        }
        Ok(())
    }

    // --- Bedingungen -------------------------------------------------------

    fn cond_or(&mut self) -> Result<Cond, CompileError> {
        let mut lhs = self.cond_and()?;
        while matches!(self.peek(), Some(t) if t.is_word("OR")) {
            self.pos += 1;
            let rhs = self.cond_and()?;
            lhs = Cond::Or(Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn cond_and(&mut self) -> Result<Cond, CompileError> {
        let mut lhs = self.cond_not()?;
        while matches!(self.peek(), Some(t) if t.is_word("AND")) {
            self.pos += 1;
            let rhs = self.cond_not()?;
            lhs = Cond::And(Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn cond_not(&mut self) -> Result<Cond, CompileError> {
        if matches!(self.peek(), Some(t) if t.is_word("NOT")) {
            self.pos += 1;
            return Ok(Cond::Not(Box::new(self.cond_not()?)));
        }
        self.cond_atom()
    }

    fn cond_atom(&mut self) -> Result<Cond, CompileError> {
        // Geklammerte Bedingung versuchen; sonst als Vergleich mit Klammerausdruck lesen.
        if matches!(self.peek(), Some(t) if t.is_punct("(")) {
            let save = self.pos;
            self.pos += 1;
            if let Ok(c) = self.cond_or() {
                if matches!(self.peek(), Some(t) if t.is_punct(")")) {
                    self.pos += 1;
                    return Ok(c);
                }
            }
            self.pos = save;
        }
        let lhs = self.concat()?;
        if matches!(self.peek(), Some(token) if token.is_word("O")) {
            self.pos += 1;
            let mask = self.concat()?;
            return Ok(Cond::BitSet(lhs, mask));
        }
        if matches!(self.peek(), Some(token) if token.is_word("IN")) {
            self.pos += 1;
            let values = self.concat()?;
            return Ok(Cond::In(lhs, values));
        }
        if matches!(self.peek(), Some(token) if token.is_word("NOT"))
            && matches!(self.peek_at(1), Some(token) if token.is_word("IN"))
        {
            self.pos += 2;
            let values = self.concat()?;
            return Ok(Cond::Not(Box::new(Cond::In(lhs, values))));
        }
        if self.peek().is_none()
            || matches!(self.peek(), Some(token) if token.is_word("AND") || token.is_word("OR") || token.is_punct(")"))
        {
            return Ok(Cond::Truthy(lhs));
        }
        if matches!(self.peek(), Some(token) if token.is_word("Z")) {
            self.pos += 1;
            let mask = self.concat()?;
            return Ok(Cond::BitClear(lhs, mask));
        }
        if matches!(self.peek(), Some(token) if token.is_word("BETWEEN")) {
            self.pos += 1;
            let low = self.concat()?;
            if !matches!(self.peek(), Some(token) if token.is_word("AND")) {
                return err(self.line, "BETWEEN expects AND");
            }
            self.pos += 1;
            let high = self.concat()?;
            return Ok(Cond::Between(lhs, low, high));
        }
        if matches!(self.peek(), Some(token) if token.is_word("NOT"))
            && matches!(self.peek_at(1), Some(token) if token.is_word("BETWEEN"))
        {
            self.pos += 2;
            let low = self.concat()?;
            if !matches!(self.peek(), Some(token) if token.is_word("AND")) {
                return err(self.line, "BETWEEN expects AND");
            }
            self.pos += 1;
            let high = self.concat()?;
            return Ok(Cond::Not(Box::new(Cond::Between(lhs, low, high))));
        }
        if matches!(self.peek(), Some(token) if token.is_word("CP") || token.is_word("NP")) {
            let negated = self.peek().is_some_and(|token| token.is_word("NP"));
            self.pos += 1;
            let pattern = self.concat()?;
            return Ok(Cond::Pattern {
                value: lhs,
                pattern,
                negated,
            });
        }
        if matches!(self.peek(), Some(token) if token.is_word("CS") || token.is_word("NS")) {
            let negated = self.peek().is_some_and(|token| token.is_word("NS"));
            self.pos += 1;
            let needle = self.concat()?;
            return Ok(Cond::Contains {
                value: lhs,
                needle,
                negated,
            });
        }
        if matches!(self.peek(), Some(token) if token.is_word("CA") || token.is_word("NA")) {
            let negated = self.peek().is_some_and(|token| token.is_word("NA"));
            self.pos += 1;
            let chars = self.concat()?;
            return Ok(Cond::ContainsAny {
                value: lhs,
                chars,
                negated,
            });
        }
        if matches!(self.peek(), Some(token) if token.is_word("CO") || token.is_word("CN")) {
            let negated = self.peek().is_some_and(|token| token.is_word("CN"));
            self.pos += 1;
            let chars = self.concat()?;
            return Ok(Cond::ContainsOnly {
                value: lhs,
                chars,
                negated,
            });
        }
        if matches!(self.peek(), Some(token) if token.is_word("IS")) {
            self.pos += 1;
            let negate = matches!(self.peek(), Some(token) if token.is_word("NOT"));
            if negate {
                self.pos += 1;
            }
            if !matches!(self.peek(), Some(token) if token.is_word("INITIAL")) {
                if matches!(self.peek(), Some(token) if token.is_word("ASSIGNED")) {
                    self.pos += 1;
                    let condition = Cond::Assigned(lhs);
                    return Ok(if negate {
                        Cond::Not(Box::new(condition))
                    } else {
                        condition
                    });
                }
                if matches!(self.peek(), Some(token) if token.is_word("BOUND")) {
                    self.pos += 1;
                    let condition = Cond::Bound(lhs);
                    return Ok(if negate {
                        Cond::Not(Box::new(condition))
                    } else {
                        condition
                    });
                }
                if matches!(self.peek(), Some(token) if token.is_word("SUPPLIED")) {
                    self.pos += 1;
                    let condition = Cond::Supplied;
                    return Ok(if negate {
                        Cond::Not(Box::new(condition))
                    } else {
                        condition
                    });
                }
                return err(self.line, "IS expects INITIAL, ASSIGNED, BOUND or SUPPLIED");
            }
            self.pos += 1;
            let condition = Cond::Initial(lhs);
            return Ok(if negate {
                Cond::Not(Box::new(condition))
            } else {
                condition
            });
        }
        let op = match self.peek() {
            Some(t) if t.is_punct("=") || t.is_word("EQ") => CmpOp::Eq,
            Some(t) if t.is_punct("<>") || t.is_word("NE") => CmpOp::Ne,
            Some(t) if t.is_punct("<") || t.is_word("LT") => CmpOp::Lt,
            Some(t) if t.is_punct(">") || t.is_word("GT") => CmpOp::Gt,
            Some(t) if t.is_punct("<=") || t.is_word("LE") => CmpOp::Le,
            Some(t) if t.is_punct(">=") || t.is_word("GE") => CmpOp::Ge,
            _ => return err(self.line, "Comparison operator expected"),
        };
        self.pos += 1;
        let rhs = self.concat()?;
        Ok(Cond::Cmp(op, lhs, rhs))
    }

    // --- Ausdrücke ---------------------------------------------------------

    fn concat(&mut self) -> Result<Expr, CompileError> {
        let first = self.add()?;
        if !matches!(self.peek(), Some(t) if t.is_punct("&&") || t.is_punct("&")) {
            return Ok(first);
        }
        let mut parts = vec![first];
        while matches!(self.peek(), Some(t) if t.is_punct("&&") || t.is_punct("&")) {
            self.pos += 1;
            parts.push(self.add()?);
        }
        Ok(Expr::Concat(parts))
    }

    fn add(&mut self) -> Result<Expr, CompileError> {
        let mut lhs = self.mul()?;
        loop {
            let op = match self.peek() {
                Some(t) if t.is_punct("+") => BinOp::Add,
                Some(t) if t.is_punct("-") => BinOp::Sub,
                _ => break,
            };
            self.pos += 1;
            let rhs = self.mul()?;
            lhs = Expr::Bin(op, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn mul(&mut self) -> Result<Expr, CompileError> {
        let mut lhs = self.unary()?;
        loop {
            let op = match self.peek() {
                Some(t) if t.is_punct("*") => BinOp::Mul,
                Some(t) if t.is_punct("/") => BinOp::Div,
                Some(t) if t.is_word("DIV") => BinOp::IntDiv,
                Some(t) if t.is_word("MOD") => BinOp::Mod,
                Some(t) if t.is_word("BIT-AND") => BinOp::BitAnd,
                _ => break,
            };
            self.pos += 1;
            let rhs = self.unary()?;
            lhs = Expr::Bin(op, Box::new(lhs), Box::new(rhs));
        }
        Ok(lhs)
    }

    fn unary(&mut self) -> Result<Expr, CompileError> {
        if matches!(self.peek(), Some(t) if t.is_punct("-")) {
            self.pos += 1;
            return Ok(Expr::Neg(Box::new(self.unary()?)));
        }
        self.primary()
    }

    /// Erkennt `name+off(len)` (Teilfeld); liefert das Ergebnis, wenn das Muster passt.
    fn try_slice(&mut self, name: &str) -> Result<Option<Expr>, CompileError> {
        let matches_pattern = matches!(self.peek(), Some(t) if t.is_punct("+"))
            && matches!(self.peek_at(2), Some(t) if t.is_punct("("))
            && matches!(self.peek_at(4), Some(t) if t.is_punct(")"));
        if !matches_pattern {
            return Ok(None);
        }
        let off_token = self.peek_at(1).unwrap();
        let len_token = self.peek_at(3).unwrap();
        let off = simple_slice_expr(off_token, self.line)?;
        let len = simple_slice_expr(len_token, self.line)?;
        self.pos += 5;
        Ok(Some(match (off, len) {
            (Expr::Int(off), Expr::Int(len)) => {
                if len == 0 {
                    return err(self.line, "Substring length must be greater than 0");
                }
                Expr::Slice {
                    name: name.to_lowercase(),
                    off: off as usize,
                    len: len as usize,
                }
            }
            (off, len) => Expr::DynamicSlice {
                name: name.to_lowercase(),
                off: Box::new(off),
                len: Box::new(len),
            },
        }))
    }

    /// Parameterliste eines Methodenaufrufs. ABAP kennt keine Kommas: `p = a`, optional mit
    /// EXPORTING/IMPORTING/CHANGING/RECEIVING. `closing`: Liste endet mit `)`, sonst am Tokenende.
    fn arg_list(&mut self, closing: bool) -> Result<(Vec<NamedArg>, Option<Expr>), CompileError> {
        let mut args = Vec::new();
        let mut receiving: Option<Expr> = None;
        let mut changing: Option<bool> = None;
        let mut recv_mode = false;
        loop {
            let Some(t) = self.peek().cloned() else {
                if closing {
                    return err(self.line, "missing closing parenthesis in call");
                }
                break;
            };
            if closing && t.is_punct(")") {
                self.pos += 1;
                break;
            }
            if t.is_punct(",") {
                return err(self.line, "Comma is not allowed in ABAP parameter lists");
            }
            if t.is_word("EXPORTING") || t.is_word("IMPORTING") {
                self.pos += 1;
                changing = Some(false);
                recv_mode = false;
                continue;
            }
            if t.is_word("CHANGING") {
                self.pos += 1;
                changing = Some(true);
                recv_mode = false;
                continue;
            }
            if t.is_word("RECEIVING") {
                self.pos += 1;
                recv_mode = true;
                continue;
            }
            if t.is_word("EXCEPTIONS") {
                self.pos = self.toks.len();
                break;
            }
            let named =
                t.kind == Kind::Word && matches!(self.peek_at(1), Some(n) if n.is_punct("="));
            let name = if named {
                self.pos += 2;
                Some(t.text.to_lowercase())
            } else {
                None
            };
            let expr = self.concat()?;
            if recv_mode {
                if receiving.is_some() {
                    return err(self.line, "RECEIVING allowed only once");
                }
                receiving = Some(expr);
            } else {
                args.push(NamedArg {
                    name,
                    changing,
                    expr,
                });
            }
        }
        Ok((args, receiving))
    }

    /// Primärausdruck mit anschließender Verkettung über `->`.
    fn primary(&mut self) -> Result<Expr, CompileError> {
        let base = self.primary_base()?;
        self.chain_on(base)
    }

    /// Hängt Schritte `->name` bzw. `->name( args )` an `base` an. Ohne Schritte bleibt `base` unverändert.
    fn chain_on(&mut self, base: Expr) -> Result<Expr, CompileError> {
        let mut steps = Vec::new();
        while matches!(self.peek(), Some(token) if token.is_punct("->")) {
            self.pos += 1;
            let mut method = self
                .peek()
                .filter(|token| token.kind == Kind::Word)
                .map(|token| token.text.to_lowercase())
                .ok_or_else(|| CompileError {
                    line: self.line,
                    message: "Method name expected after '->'".into(),
                })?;
            self.pos += 1;
            if matches!(self.peek(), Some(token) if token.is_punct("~")) {
                self.pos += 1;
                let part = self
                    .peek()
                    .filter(|token| token.kind == Kind::Word)
                    .map(|token| token.text.to_lowercase())
                    .ok_or_else(|| CompileError {
                        line: self.line,
                        message: "Interface method expected after '~'".into(),
                    })?;
                self.pos += 1;
                method = format!("{method}~{part}");
            }
            let args = if matches!(self.peek(), Some(token) if token.is_punct("(")) {
                self.pos += 1;
                let (args, receiving) = self.arg_list(true)?;
                if receiving.is_some() {
                    return err(self.line, "RECEIVING is only allowed with CALL METHOD");
                }
                Some(args)
            } else {
                None
            };
            steps.push(ChainStep { method, args });
        }
        if steps.is_empty() {
            return Ok(base);
        }
        Ok(Expr::Chain {
            base: Box::new(base),
            steps,
        })
    }

    fn primary_base(&mut self) -> Result<Expr, CompileError> {
        let Some(t) = self.peek().cloned() else {
            return err(self.line, "Expression ends unexpectedly");
        };
        self.pos += 1;
        match t.kind {
            Kind::Punct if t.text == "(" => {
                let e = self.concat()?;
                match self.peek() {
                    Some(c) if c.is_punct(")") => {
                        self.pos += 1;
                        Ok(e)
                    }
                    _ => err(self.line, "missing closing parenthesis"),
                }
            }
            Kind::Literal => match literal_content(&t.text) {
                Some(s) => Ok(Expr::Lit(s)),
                None => err(self.line, format!("invalid literal: {}", t.text)),
            },
            Kind::Template => parse_template(&t.text, self.line),
            // Byteliteral `X'FF01'`: das Wort X und das Literal stehen direkt nebeneinander (FR-014)
            Kind::Word
                if t.text.eq_ignore_ascii_case("x")
                    && matches!(self.peek(), Some(n) if n.kind == Kind::Literal
                        && n.line == t.line && n.col == t.col + 1) =>
            {
                let literal = self.peek().cloned().unwrap();
                self.pos += 1;
                let digits = literal_content(&literal.text).unwrap_or_default();
                match parse_hex_bytes(&digits) {
                    Some(bytes) => Ok(Expr::Bytes(bytes)),
                    None => err(
                        self.line,
                        format!("invalid byte literal: X'{digits}' (hex digits in pairs)"),
                    ),
                }
            }
            Kind::Word if t.text.chars().all(|c| c.is_ascii_digit()) => t
                .text
                .parse::<i64>()
                .map(Expr::Int)
                .or_else(|_| err(self.line, format!("Number too large: {}", t.text))),
            Kind::Word if matches!(self.peek(), Some(n) if n.is_punct("=>") || n.is_punct("~")) => {
                let separator = self.peek().cloned().unwrap();
                self.pos += 1;
                let Some(mut name) = self.peek().cloned().filter(|name| name.kind == Kind::Word)
                else {
                    return err(self.line, "Name expected after '{separator}'");
                };
                debug!(
                    "parsed: {}{:?}{:?}",
                    name.text,
                    separator,
                    self.peek().cloned()
                );
                self.pos += 1;
                if matches!(self.peek(), Some(token) if token.is_punct("~")) {
                    self.pos += 1;
                    let method = self
                        .peek()
                        .filter(|token| token.kind == Kind::Word)
                        .ok_or_else(|| CompileError {
                            line: self.line,
                            message: "Interface method expected after '~'".into(),
                        })?;
                    name.text = format!("{}~{}", name.text, method.text);
                    self.pos += 1;
                }
                if matches!(self.peek(), Some(token) if token.is_punct("-"))
                    && matches!(self.peek_at(1), Some(token) if token.kind == Kind::Word)
                {
                    name.text.push('-');
                    name.text.push_str(&self.peek_at(1).unwrap().text);
                    self.pos += 2;
                }
                let separator = if separator.is_punct("~") { "~" } else { "=>" };
                if matches!(self.peek(), Some(p) if p.is_punct("(")) {
                    self.pos += 1;
                    let (args, receiving) = self.arg_list(true)?;
                    if receiving.is_some() {
                        return err(self.line, "RECEIVING is only allowed with CALL METHOD");
                    }
                    let method = if separator == "~" {
                        format!("{}~{}", t.text.to_lowercase(), name.text.to_lowercase())
                    } else {
                        name.text.to_lowercase()
                    };
                    if matches!(self.peek(), Some(token) if token.is_punct("->")) {
                        return self.chain_on(Expr::StaticCall {
                            class: t.text.to_lowercase(),
                            method,
                            args,
                        });
                    }
                    return Ok(Expr::StaticCall {
                        class: t.text.to_lowercase(),
                        method,
                        args,
                    });
                }
                if separator == "~" {
                    Ok(Expr::Attr {
                        obj: "me".into(),
                        attr: format!("{}~{}", t.text.to_lowercase(), name.text.to_lowercase()),
                    })
                } else {
                    Ok(Expr::Var(format!(
                        "{}=>{}",
                        t.text.to_lowercase(),
                        name.text.to_lowercase()
                    )))
                }
            }
            Kind::Word
                if t.text.starts_with('<')
                    && t.text.ends_with('>')
                    && matches!(self.peek(), Some(token) if token.is_punct("(")) =>
            {
                self.pos += 1;
                let len = self
                    .peek()
                    .ok_or_else(|| CompileError {
                        line: self.line,
                        message: "Substring length expected".into(),
                    })?
                    .clone();
                self.pos += 1;
                if !matches!(self.peek(), Some(token) if token.is_punct(")")) {
                    return err(self.line, "Substring: ')' expected");
                }
                self.pos += 1;
                let Expr::Int(len) = simple_slice_expr(&len, self.line)? else {
                    return err(
                        self.line,
                        "dynamic substring as field symbol is handled externally",
                    );
                };
                Ok(Expr::Slice {
                    name: t.text.to_lowercase(),
                    off: 0,
                    len: len as usize,
                })
            }
            Kind::Word
                if matches!(self.peek(), Some(token) if token.is_punct("["))
                    && matches!(self.peek_at(1), Some(token) if token.is_punct("]")) =>
            {
                self.pos += 2;
                Ok(Expr::Var(t.text.to_lowercase()))
            }
            // Teilfeld: `name(len)` und `struct-komp(len)`, die Klammer direkt am Namen. Ein
            // Methodenaufruf schreibt `meth( len )` mit Leerzeichen. Eingebaute Funktionen bleiben Aufrufe.
            Kind::Word
                if !is_builtin_function(&t.text)
                    && matches!(self.peek(), Some(token) if token.is_punct("("))
                    && self.is_slice_paren(&t) =>
            {
                self.pos += 1;
                let len_token = self
                    .peek()
                    .ok_or_else(|| CompileError {
                        line: self.line,
                        message: "Substring length expected".into(),
                    })?
                    .clone();
                self.pos += 1;
                if !matches!(self.peek(), Some(token) if token.is_punct(")")) {
                    return err(self.line, "Substring: ')' expected");
                }
                self.pos += 1;
                let name = t.text.to_lowercase();
                match simple_slice_expr(&len_token, self.line)? {
                    Expr::Int(len) if len > 0 => Ok(Expr::Slice {
                        name,
                        off: 0,
                        len: len as usize,
                    }),
                    Expr::Int(_) => err(self.line, "Substring length must be greater than 0"),
                    len => Ok(Expr::DynamicSlice {
                        name,
                        off: Box::new(Expr::Int(0)),
                        len: Box::new(len),
                    }),
                }
            }
            Kind::Word if matches!(self.peek(), Some(token) if token.is_punct("(")) => {
                self.pos += 1;
                if t.is_word("boolc") {
                    let condition = self.cond_or()?;
                    if !matches!(self.peek(), Some(token) if token.is_punct(")")) {
                        return err(self.line, "boolc: ')' expected");
                    }
                    self.pos += 1;
                    return Ok(Expr::Bool(Box::new(condition)));
                }
                if t.is_word("strlen") {
                    let value = self.concat()?;
                    if !matches!(self.peek(), Some(token) if token.is_punct(")")) {
                        return err(self.line, "strlen: ')' expected");
                    }
                    self.pos += 1;
                    return Ok(Expr::StrLen(Box::new(value)));
                }
                // xstrlen( ): Länge eines Bytefelds oder xstring in Bytes (FR-014)
                if t.is_word("xstrlen") {
                    let value = self.concat()?;
                    if !matches!(self.peek(), Some(token) if token.is_punct(")")) {
                        return err(self.line, "xstrlen: ')' expected");
                    }
                    self.pos += 1;
                    return Ok(Expr::XStrLen(Box::new(value)));
                }
                let (mut args, receiving) = self.arg_list(true)?;
                if receiving.is_some() {
                    return err(self.line, "RECEIVING is only allowed with CALL METHOD");
                }
                if t.is_word("lines") && args.len() == 1 && args[0].name.is_none() {
                    return Ok(Expr::Lines(Box::new(args.remove(0).expr)));
                }
                if matches!(self.peek(), Some(token) if token.is_punct("->")) {
                    return self.chain_on(Expr::Call {
                        recv: "me".into(),
                        method: t.text.to_lowercase(),
                        args,
                    });
                }
                Ok(Expr::Call {
                    recv: "me".into(),
                    method: t.text.to_lowercase(),
                    args,
                })
            }
            Kind::Word if matches!(self.peek(), Some(n) if n.is_punct("->")) => {
                self.pos += 1;
                if matches!(self.peek(), Some(token) if token.is_punct("*")) {
                    self.pos += 1;
                    return Ok(Expr::Attr {
                        obj: t.text.to_lowercase(),
                        attr: "*".into(),
                    });
                }
                let Some(a) = self.peek().cloned().filter(|a| a.kind == Kind::Word) else {
                    return err(self.line, "Attribute or method name expected after '->'");
                };
                self.pos += 1;
                let method_name = if matches!(self.peek(), Some(token) if token.is_punct("~")) {
                    self.pos += 1;
                    let method = self
                        .peek()
                        .filter(|token| token.kind == Kind::Word)
                        .ok_or_else(|| CompileError {
                            line: self.line,
                            message: "Interface method expected after '~'".into(),
                        })?
                        .text
                        .to_lowercase();
                    self.pos += 1;
                    format!("{}~{}", a.text.to_lowercase(), method)
                } else {
                    a.text.to_lowercase()
                };
                if matches!(self.peek(), Some(p) if p.is_punct("(")) {
                    self.pos += 1;
                    let (args, receiving) = self.arg_list(true)?;
                    if receiving.is_some() {
                        return err(self.line, "RECEIVING is only allowed with CALL METHOD");
                    }
                    if matches!(self.peek(), Some(token) if token.is_punct("->")) {
                        return self.chain_on(Expr::Call {
                            recv: t.text.to_lowercase(),
                            method: method_name,
                            args,
                        });
                    }
                    return Ok(Expr::Call {
                        recv: t.text.to_lowercase(),
                        method: method_name,
                        args,
                    });
                }
                Ok(Expr::Attr {
                    obj: t.text.to_lowercase(),
                    attr: method_name,
                })
            }
            Kind::Word => match self.try_slice(&t.text)? {
                Some(s) => Ok(s),
                None => Ok(Expr::Var(t.text.to_lowercase())),
            },
            _ => {
                debug!(
                    "unexpected token here {}:{} {:?}",
                    self.line, self.pos, self.toks
                );
                err(self.line, format!("unexpected token '{}'", t.text))
            }
        }
    }
}

/// Parameterliste ohne Klammern (CALL METHOD ... EXPORTING ...). Liefert Argumente und RECEIVING-Ziel.
pub fn parse_call_args(
    toks: &[Token],
    line: usize,
) -> Result<(Vec<NamedArg>, Option<Expr>), CompileError> {
    let mut p = Parser { toks, pos: 0, line };
    let r = p.arg_list(false)?;
    p.finish(toks)?;
    Ok(r)
}
