/*
 * Copyright (C) 2026 The Android Open Source Project
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

use pest::Parser;
use pest::iterators::Pairs;
use pest::pratt_parser::{Assoc, Op, PrattParser};
use pest_derive::Parser;
use std::sync::OnceLock;

#[derive(Parser)]
#[grammar_inline = r#"
    expression = _{ SOI ~ expr ~ EOI }
    expr       = { primary ~ (bin_op ~ primary)* }
    primary    = _{ leaf_cond | "(" ~ expr ~ ")" | unary_op ~ primary }
    bin_op     = _{ and | or }
    and        = { "&&" }
    or         = { "||" }
    unary_op   = { "!" }
    leaf_cond  = @{ (ASCII_ALPHA | "_") ~ (ASCII_ALPHANUMERIC | "_" | "-" )* }

    WHITESPACE = _{ " " | "\t" | "\r" | "\n" }
"#]
pub struct ConditionParser;

/// Abstract Syntax Tree for orchestration conditions
#[derive(Debug, PartialEq, Clone)]
pub enum ConditionExpr {
    /// Logical AND of two expressions
    And(Box<ConditionExpr>, Box<ConditionExpr>),
    /// Logical OR of two expressions
    Or(Box<ConditionExpr>, Box<ConditionExpr>),
    /// Logical NOT of an expression
    Not(Box<ConditionExpr>),
    /// A leaf condition (power state, vehicle state, or custom mode)
    Leaf(String),
}

static PRATT_PARSER: OnceLock<PrattParser<Rule>> = OnceLock::new();

fn get_pratt() -> &'static PrattParser<Rule> {
    PRATT_PARSER.get_or_init(|| {
        PrattParser::new()
            .op(Op::infix(Rule::or, Assoc::Left))
            .op(Op::infix(Rule::and, Assoc::Left))
            .op(Op::prefix(Rule::unary_op))
    })
}

/// Parses an orchestration condition string into a `ConditionExpr` AST.
pub fn parse(input: &str) -> Result<ConditionExpr, Box<pest::error::Error<Rule>>> {
    // Since expression is _{ SOI ~ expr ~ EOI }, we need to find the expr node.
    let expr_node = ConditionParser::parse(Rule::expression, input)
        .map_err(Box::new)?
        .find(|p| p.as_rule() == Rule::expr)
        .expect("expression rule should contain an expr node");
    Ok(eval(expr_node.into_inner()))
}

fn eval(pairs: Pairs<Rule>) -> ConditionExpr {
    get_pratt()
        .map_primary(|primary| match primary.as_rule() {
            Rule::leaf_cond => ConditionExpr::Leaf(primary.as_str().trim().to_string()),
            Rule::expr => eval(primary.into_inner()),
            _ => unreachable!("Unexpected rule: {:?}", primary.as_rule()),
        })
        .map_prefix(|op, rhs| match op.as_rule() {
            Rule::unary_op => ConditionExpr::Not(Box::new(rhs)),
            _ => unreachable!(),
        })
        .map_infix(|lhs, op, rhs| match op.as_rule() {
            Rule::and => ConditionExpr::And(Box::new(lhs), Box::new(rhs)),
            Rule::or => ConditionExpr::Or(Box::new(lhs), Box::new(rhs)),
            _ => unreachable!(),
        })
        .parse(pairs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_simple() {
        let expr = parse("A").unwrap();
        assert_eq!(expr, ConditionExpr::Leaf("A".to_string()));
    }

    #[test]
    fn test_parse_and() {
        let expr = parse("A && B").unwrap();
        assert_eq!(
            expr,
            ConditionExpr::And(
                Box::new(ConditionExpr::Leaf("A".to_string())),
                Box::new(ConditionExpr::Leaf("B".to_string()))
            )
        );
    }

    #[test]
    fn test_parse_complex() {
        let input = "!(A || B) && C";
        let expr = parse(input).unwrap();
        assert_eq!(
            expr,
            ConditionExpr::And(
                Box::new(ConditionExpr::Not(Box::new(ConditionExpr::Or(
                    Box::new(ConditionExpr::Leaf("A".to_string())),
                    Box::new(ConditionExpr::Leaf("B".to_string()))
                )))),
                Box::new(ConditionExpr::Leaf("C".to_string()))
            )
        );
    }

    #[test]
    fn test_parse_with_hyphen() {
        let input = "power-on && driving";
        let expr = parse(input).unwrap();
        assert_eq!(
            expr,
            ConditionExpr::And(
                Box::new(ConditionExpr::Leaf("power-on".to_string())),
                Box::new(ConditionExpr::Leaf("driving".to_string()))
            )
        );
    }
}
