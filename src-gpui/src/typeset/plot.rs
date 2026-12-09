use std::collections::HashMap;
use std::f64::consts::{E, PI};

#[derive(Debug, Clone, PartialEq)]
pub struct PlotSeries {
    pub label: String,
    pub points: Vec<(f64, f64)>,
}

/// Restricted safe mathematical expression evaluator (`exprParser.ts` port).
/// Supports `+`, `-`, `*`, `/`, `^`, parentheses, variables (`x`, `t`, `a`, `b`, `c`),
/// constants (`pi`, `e`, `tau`), and 21 whitelisted math/activation functions.
pub fn eval_math_expr(expr: &str, x: f64) -> Result<f64, String> {
    let mut vars = HashMap::new();
    vars.insert("x", x);
    eval_math_expr_vars(expr, &vars)
}

pub fn eval_math_expr_vars(expr: &str, vars: &HashMap<&str, f64>) -> Result<f64, String> {
    let tokens = tokenize(expr)?;
    let mut pos = 0usize;
    let val = parse_add_sub(&tokens, &mut pos, vars)?;
    if pos != tokens.len() {
        return Err(format!("Unexpected token near '{}'", tokens[pos]));
    }
    Ok(val)
}

pub fn sample_function_series(
    expr: &str,
    label: &str,
    x_min: f64,
    x_max: f64,
    samples: usize,
) -> Result<PlotSeries, String> {
    let mut vars = HashMap::new();
    vars.insert("a", 1.0);
    vars.insert("b", 1.0);
    vars.insert("c", 0.0);
    sample_function_series_vars(expr, label, x_min, x_max, samples, &vars)
}

pub fn sample_function_series_vars(
    expr: &str,
    label: &str,
    x_min: f64,
    x_max: f64,
    samples: usize,
    base_vars: &HashMap<&str, f64>,
) -> Result<PlotSeries, String> {
    if !x_min.is_finite() || !x_max.is_finite() || x_max <= x_min {
        return Err("Invalid plot domain [xMin, xMax].".to_string());
    }
    let n = samples.clamp(8, 512);
    let mut points = Vec::with_capacity(n);
    let mut vars = base_vars.clone();
    let mut prev_y: Option<f64> = None;
    for i in 0..n {
        let t = i as f64 / (n - 1) as f64;
        let x = x_min + t * (x_max - x_min);
        vars.insert("x", x);
        vars.insert("t", x);
        let y = eval_math_expr_vars(expr, &vars)?;
        if y.is_finite() {
            if let Some(py) = prev_y
                && (y - py).abs() > 250.0
            {
                points.push((x, f64::NAN));
            }
            points.push((x, y));
            prev_y = Some(y);
        } else {
            points.push((x, f64::NAN));
            prev_y = None;
        }
    }
    Ok(PlotSeries {
        label: label.to_string(),
        points,
    })
}

fn tokenize(input: &str) -> Result<Vec<String>, String> {
    let mut tokens = Vec::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if ch.is_whitespace() {
            i += 1;
        } else if ch.is_ascii_digit() || ch == '.' {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            tokens.push(chars[start..i].iter().collect());
        } else if ch.is_ascii_alphabetic() || ch == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            tokens.push(chars[start..i].iter().collect());
        } else if "+-*/^(),".contains(ch) {
            tokens.push(ch.to_string());
            i += 1;
        } else {
            return Err(format!("Unsupported character '{ch}' in expression"));
        }
    }
    Ok(tokens)
}

fn parse_add_sub(
    tokens: &[String],
    pos: &mut usize,
    vars: &HashMap<&str, f64>,
) -> Result<f64, String> {
    let mut left = parse_mul_div(tokens, pos, vars)?;
    while *pos < tokens.len() && (tokens[*pos] == "+" || tokens[*pos] == "-") {
        let op = tokens[*pos].as_str();
        *pos += 1;
        let right = parse_mul_div(tokens, pos, vars)?;
        left = if op == "+" {
            left + right
        } else {
            left - right
        };
    }
    Ok(left)
}

fn parse_mul_div(
    tokens: &[String],
    pos: &mut usize,
    vars: &HashMap<&str, f64>,
) -> Result<f64, String> {
    let mut left = parse_pow(tokens, pos, vars)?;
    while *pos < tokens.len() && (tokens[*pos] == "*" || tokens[*pos] == "/") {
        let op = tokens[*pos].as_str();
        *pos += 1;
        let right = parse_pow(tokens, pos, vars)?;
        left = if op == "*" {
            left * right
        } else if right.abs() < 1e-12 {
            f64::NAN
        } else {
            left / right
        };
    }
    Ok(left)
}

fn parse_pow(tokens: &[String], pos: &mut usize, vars: &HashMap<&str, f64>) -> Result<f64, String> {
    let base = parse_unary(tokens, pos, vars)?;
    if *pos < tokens.len() && tokens[*pos] == "^" {
        *pos += 1;
        let exp = parse_pow(tokens, pos, vars)?;
        Ok(base.powf(exp))
    } else {
        Ok(base)
    }
}

fn parse_unary(
    tokens: &[String],
    pos: &mut usize,
    vars: &HashMap<&str, f64>,
) -> Result<f64, String> {
    if *pos < tokens.len() && tokens[*pos] == "-" {
        *pos += 1;
        return Ok(-parse_unary(tokens, pos, vars)?);
    }
    if *pos < tokens.len() && tokens[*pos] == "+" {
        *pos += 1;
        return parse_unary(tokens, pos, vars);
    }
    parse_primary(tokens, pos, vars)
}

fn parse_primary(
    tokens: &[String],
    pos: &mut usize,
    vars: &HashMap<&str, f64>,
) -> Result<f64, String> {
    if *pos >= tokens.len() {
        return Err("Unexpected end of expression".to_string());
    }
    let tok = tokens[*pos].clone();
    if tok == "(" {
        *pos += 1;
        let v = parse_add_sub(tokens, pos, vars)?;
        if *pos >= tokens.len() || tokens[*pos] != ")" {
            return Err("Missing closing ')'".to_string());
        }
        *pos += 1;
        return Ok(v);
    }
    *pos += 1;
    if let Ok(num) = tok.parse::<f64>() {
        return Ok(num);
    }
    let lower = tok.to_ascii_lowercase();
    if let Some(&v) = vars.get(lower.as_str()) {
        return Ok(v);
    }
    match lower.as_str() {
        "x" | "t" => Ok(vars.get("x").copied().unwrap_or(0.0)),
        "pi" => Ok(PI),
        "e" => Ok(E),
        "tau" => Ok(PI * 2.0),
        func @ ("sin" | "cos" | "tan" | "asin" | "acos" | "atan" | "sinh" | "cosh" | "tanh"
        | "exp" | "ln" | "log10" | "log" | "sqrt" | "abs" | "floor" | "ceil" | "min"
        | "max" | "clamp" | "sigmoid" | "relu") => {
            if *pos >= tokens.len() || tokens[*pos] != "(" {
                return Err(format!("Expected '(' after '{func}'"));
            }
            *pos += 1;
            let mut args = Vec::new();
            if *pos < tokens.len() && tokens[*pos] != ")" {
                loop {
                    args.push(parse_add_sub(tokens, pos, vars)?);
                    if *pos < tokens.len() && tokens[*pos] == "," {
                        *pos += 1;
                    } else {
                        break;
                    }
                }
            }
            if *pos >= tokens.len() || tokens[*pos] != ")" {
                return Err(format!("Missing ')' after '{func}(...)'"));
            }
            *pos += 1;
            let one = |name: &str| -> Result<f64, String> {
                if args.len() != 1 {
                    return Err(format!("'{name}' expects 1 argument"));
                }
                Ok(args[0])
            };
            Ok(match func {
                "sin" => one(func)?.sin(),
                "cos" => one(func)?.cos(),
                "tan" => {
                    let a = one(func)?;
                    if a.cos().abs() < 1e-12 {
                        f64::NAN
                    } else {
                        a.tan()
                    }
                }
                "asin" => one(func)?.asin(),
                "acos" => one(func)?.acos(),
                "atan" => one(func)?.atan(),
                "sinh" => one(func)?.sinh(),
                "cosh" => one(func)?.cosh(),
                "tanh" => one(func)?.tanh(),
                "exp" => one(func)?.exp(),
                "ln" => {
                    let a = one(func)?;
                    if a <= 0.0 { f64::NAN } else { a.ln() }
                }
                "log10" | "log" => {
                    let a = one(func)?;
                    if a <= 0.0 { f64::NAN } else { a.log10() }
                }
                "sqrt" => {
                    let a = one(func)?;
                    if a < 0.0 { f64::NAN } else { a.sqrt() }
                }
                "abs" => one(func)?.abs(),
                "floor" => one(func)?.floor(),
                "ceil" => one(func)?.ceil(),
                "sigmoid" => 1.0 / (1.0 + (-one(func)?).exp()),
                "relu" => one(func)?.max(0.0),
                "min" => {
                    if args.is_empty() {
                        return Err("'min' requires at least 1 argument".to_string());
                    }
                    args.into_iter().fold(f64::INFINITY, f64::min)
                }
                "max" => {
                    if args.is_empty() {
                        return Err("'max' requires at least 1 argument".to_string());
                    }
                    args.into_iter().fold(f64::NEG_INFINITY, f64::max)
                }
                "clamp" => {
                    if args.len() != 3 {
                        return Err("'clamp' expects 3 arguments (x, lo, hi)".to_string());
                    }
                    args[0].max(args[1]).min(args[2])
                }
                _ => unreachable!(),
            })
        }
        _ => Err(format!("Unknown identifier '{tok}'")),
    }
}
