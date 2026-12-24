//! Exact arithmetic for the assistant. A model that does sums in its head is
//! wrong often enough to matter, so every number it works out goes through
//! this small parser instead.

use serde_json::{Value, json};

use super::{Args, Hears, Tool, ToolContext, schema, text};
use jatayu_core::error::Result;

pub(super) static TOOLS: &[Tool] = &[Tool {
    hears: Some(Hears::Own),
    ..tool!(
        "calculate",
        Read,
        Purpose,
        schema(
            vec![(
                "expression",
                text(
                    "The arithmetic to work out: numbers, + - * / ^, parentheses, unary minus, \
                     round(x, n), min(...), max(...), floor(x) and ceil(x)."
                )
            )],
            &["expression"]
        ),
        "Evaluate an arithmetic expression exactly. Use this for every sum, average, percentage \
         or comparison \u{2014} never do arithmetic in your head. Supports + - * / ^, \
         parentheses, unary minus, round(x, n), min(a, b, ...), max(a, b, ...), floor(x) and \
         ceil(x). Answers the number.",
        run_calculate
    )
}];

fn run_calculate(ctx: &ToolContext<'_>, args: &Args<'_>) -> Result<Value> {
    let _ = ctx;
    let expression = args.str("expression")?.trim();
    let value = evaluate(expression).map_err(|e| args.bad(e))?;
    Ok(json!({ "expression": expression, "value": value }))
}

/// The longest expression read, in characters. A plan's sums are a line.
const MAX_EXPRESSION_CHARS: usize = 1_000;

/// How deep brackets, signs and powers may nest. The parser recurses once per
/// level, and running out of stack aborts the whole process rather than
/// failing the call, so a pathological expression -- from a page or a mail
/// the model read -- is refused well before that.
const MAX_DEPTH: u32 = 64;

/// Evaluate `input`, answering a plain message when it cannot be read.
fn evaluate(input: &str) -> std::result::Result<f64, String> {
    if input.chars().count() > MAX_EXPRESSION_CHARS {
        return Err(format!("an expression is at most {MAX_EXPRESSION_CHARS} characters"));
    }
    let mut parser = Parser { input, pos: 0, depth: 0 };
    let value = parser.expression()?;
    parser.skip_space();
    if parser.pos < parser.input.len() {
        return Err(format!("unexpected {:?}", &parser.input[parser.pos..]));
    }
    if !value.is_finite() {
        return Err("the result is not a finite number".into());
    }
    Ok(if value == 0.0 { 0.0 } else { value })
}

struct Parser<'a> {
    input: &'a str,
    pos: usize,
    /// How many [`Parser::factor`] calls are open: every way the grammar
    /// recurses goes through one.
    depth: u32,
}

impl Parser<'_> {
    fn skip_space(&mut self) {
        while let Some(c) = self.peek() {
            if c.is_whitespace() {
                self.pos += c.len_utf8();
            } else {
                break;
            }
        }
    }

    fn peek(&self) -> Option<char> {
        self.input[self.pos..].chars().next()
    }

    fn eat(&mut self, c: char) -> bool {
        self.skip_space();
        if self.peek() == Some(c) {
            self.pos += c.len_utf8();
            true
        } else {
            false
        }
    }

    fn expect(&mut self, c: char) -> std::result::Result<(), String> {
        if self.eat(c) { Ok(()) } else { Err(format!("expected {c:?}")) }
    }

    fn expression(&mut self) -> std::result::Result<f64, String> {
        let mut value = self.term()?;
        loop {
            if self.eat('+') {
                value += self.term()?;
            } else if self.eat('-') {
                value -= self.term()?;
            } else {
                break;
            }
        }
        Ok(value)
    }

    fn term(&mut self) -> std::result::Result<f64, String> {
        let mut value = self.factor()?;
        loop {
            if self.eat('*') {
                value *= self.factor()?;
            } else if self.eat('/') {
                let divisor = self.factor()?;
                if divisor == 0.0 {
                    return Err("division by zero".into());
                }
                value /= divisor;
            } else {
                break;
            }
        }
        Ok(value)
    }

    fn factor(&mut self) -> std::result::Result<f64, String> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(format!("the expression nests more than {MAX_DEPTH} deep"));
        }
        let value = self.signed();
        self.depth -= 1;
        value
    }

    fn signed(&mut self) -> std::result::Result<f64, String> {
        self.skip_space();
        if self.eat('+') {
            return self.factor();
        }
        if self.eat('-') {
            return Ok(-self.factor()?);
        }
        self.power()
    }

    fn power(&mut self) -> std::result::Result<f64, String> {
        let base = self.primary()?;
        if self.eat('^') {
            let exponent = self.factor()?;
            Ok(base.powf(exponent))
        } else {
            Ok(base)
        }
    }

    fn primary(&mut self) -> std::result::Result<f64, String> {
        self.skip_space();
        let Some(c) = self.peek() else { return Err("the expression ends early".into()) };
        if c == '(' {
            self.pos += 1;
            let value = self.expression()?;
            self.expect(')')?;
            return Ok(value);
        }
        if c.is_ascii_digit() || c == '.' {
            return self.number();
        }
        if c.is_ascii_alphabetic() || c == '_' {
            return self.function();
        }
        Err(format!("unexpected {c:?}"))
    }

    fn number(&mut self) -> std::result::Result<f64, String> {
        self.skip_space();
        let start = self.pos;
        let mut dots = 0;
        let mut digits = 0;
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() {
                digits += 1;
                self.pos += 1;
            } else if c == '.' && dots == 0 {
                dots += 1;
                self.pos += 1;
            } else {
                break;
            }
        }
        if digits == 0 {
            return Err(format!("expected a number at {:?}", &self.input[start..]));
        }
        self.input[start..self.pos]
            .parse::<f64>()
            .map_err(|_| format!("{:?} is not a number", &self.input[start..self.pos]))
    }

    fn function(&mut self) -> std::result::Result<f64, String> {
        self.skip_space();
        let start = self.pos;
        while let Some(c) = self.peek() {
            if c.is_ascii_alphanumeric() || c == '_' {
                self.pos += c.len_utf8();
            } else {
                break;
            }
        }
        let name = self.input[start..self.pos].to_ascii_lowercase();
        self.expect('(')?;
        let mut args = Vec::new();
        self.skip_space();
        if !self.eat(')') {
            loop {
                args.push(self.expression()?);
                if self.eat(',') {
                    continue;
                }
                self.expect(')')?;
                break;
            }
        }
        match name.as_str() {
            "round" => match args.as_slice() {
                [x] => Ok(x.round()),
                [x, n] => {
                    if n.fract() != 0.0 || n.abs() > 308.0 {
                        return Err(
                            "round's second argument must be a whole number of decimals".into()
                        );
                    }
                    let factor = 10f64.powi(*n as i32);
                    Ok((x * factor).round() / factor)
                }
                _ => Err("round takes one or two arguments: round(x) or round(x, n)".into()),
            },
            "min" => {
                if args.is_empty() {
                    return Err("min needs at least one number".into());
                }
                Ok(args.into_iter().fold(f64::INFINITY, f64::min))
            }
            "max" => {
                if args.is_empty() {
                    return Err("max needs at least one number".into());
                }
                Ok(args.into_iter().fold(f64::NEG_INFINITY, f64::max))
            }
            "floor" => match args.as_slice() {
                [x] => Ok(x.floor()),
                _ => Err("floor takes one argument".into()),
            },
            "ceil" => match args.as_slice() {
                [x] => Ok(x.ceil()),
                _ => Err("ceil takes one argument".into()),
            },
            _ => Err(format!("unknown function {name:?}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn precedence_and_parentheses_are_honoured() {
        assert_eq!(evaluate("2 + 3 * 4").unwrap(), 14.0);
        assert_eq!(evaluate("(2 + 3) * 4").unwrap(), 20.0);
        assert_eq!(evaluate("10 - 4 / 2").unwrap(), 8.0);
        assert_eq!(evaluate("-3 + 5").unwrap(), 2.0);
        assert_eq!(evaluate("-(2 + 3)").unwrap(), -5.0);
    }

    #[test]
    fn power_is_right_associative_and_binds_after_unary_minus() {
        assert_eq!(evaluate("2 ^ 3 ^ 2").unwrap(), 512.0);
        assert_eq!(evaluate("-2 ^ 2").unwrap(), -4.0);
        assert_eq!(evaluate("2 ^ -3").unwrap(), 0.125);
    }

    #[test]
    fn division_by_zero_is_refused() {
        assert!(evaluate("1 / 0").unwrap_err().contains("division by zero"));
        assert!(evaluate("1 / (2 - 2)").unwrap_err().contains("division by zero"));
    }

    #[test]
    fn round_and_the_other_functions_work() {
        assert_eq!(evaluate("round(1.23456, 2)").unwrap(), 1.23);
        // Deep nesting and very long input are refused, not a stack overflow.
        let deep = format!("{}1{}", "(".repeat(200), ")".repeat(200));
        assert!(evaluate(&deep).unwrap_err().contains("nests"));
        assert!(evaluate(&"-".repeat(500)).is_err());
        assert!(evaluate(&"1+".repeat(600)).unwrap_err().contains("at most"));
        let fine = format!("{}1{}", "(".repeat(20), ")".repeat(20));
        assert_eq!(evaluate(&fine).unwrap(), 1.0);
        assert_eq!(evaluate("round(2.6)").unwrap(), 3.0);
        assert_eq!(evaluate("min(4, 2, 7)").unwrap(), 2.0);
        assert_eq!(evaluate("max(4, 2, 7)").unwrap(), 7.0);
        assert_eq!(evaluate("floor(2.9)").unwrap(), 2.0);
        assert_eq!(evaluate("ceil(2.1)").unwrap(), 3.0);
        assert_eq!(evaluate(".5 + 1.5").unwrap(), 2.0);
    }
}
