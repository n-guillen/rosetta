use std::ops::ControlFlow;

use sqlparser::ast::Expr::{BinaryOp, CompoundIdentifier, Value};
use sqlparser::tokenizer::Span;
use sqlparser::ast::{BinaryOperator, Expr, FunctionArg, FunctionArgExpr, Ident, Join, ObjectName, ObjectNamePart, TableFactor, TableFunctionArgs, TableWithJoins, VisitMut, visit_expressions, visit_expressions_mut};
use sqlparser::ast::JoinOperator::{*};
use sqlparser::ast::JoinConstraint::On;
use sqlparser::ast::BinaryOperator::{Gt, Lt, GtEq, LtEq, Eq, NotEq, And, Or};

#[derive(Debug)]
pub enum OperationType {
    TrueOperation,
    GroupOperation(BinaryOperator),
}

impl OperationType {
    pub fn from_op(binary_operator: &BinaryOperator) -> Option<OperationType> {
        match binary_operator {
            Eq | NotEq | Gt | Lt | GtEq | LtEq => { 
                return Some(OperationType::TrueOperation);
            },
            op@ (And | Or) => {
                return Some(OperationType::GroupOperation(op.clone()));
            },
            _ => { return None; }
        }
    }
}

pub struct OperationRelation<'a> {
    parent: Option<&'a Expr>,
    operation: &'a Expr,
}

pub fn valid_where_optimization(collected_aliases: &Vec<String>, expression: &Expr) -> Option<(OperationType, bool)> {

    // Only allow a BinaryOp while destructuring it and determine operation type.
    let BinaryOp { left, op, right} = expression else { return None; };
    let operation_type = OperationType::from_op(op)?;

    // Determine if the operation is a valid optimization uniquely for True and Group variants.
    let mut valid = false;
    if let OperationType::TrueOperation = operation_type {
        
        // If this is a true operation (a non-grouping op) then determine
        // if a compound identifier's alias is contained in the provided
        // collected_aliases, meaning it is a potential optimization.
        valid = match (&**left, &**right) {
            
            // Checking if the compound identifier is being operated
            // against a hardcoded value (ignored) and if the alias
            // is contained in our collected aliases.
            (CompoundIdentifier(c), Value(..)) |
            (Value(..), CompoundIdentifier(c)) => {collected_aliases.contains(&c[0].to_string())},
            _ => {false},
        };

    } 
    // else if let OperationType::GroupOperation = operation_type {

    // }

    Some((operation_type, valid))
}

pub fn optimize_where(selection: &mut Option<Expr>, collected_aliases: &Vec<String>, joins: &mut Vec<Join>) -> Option<Expr> {
    let mut where_clause = selection.as_mut()?;
    let mut remote_where: Option<Expr> = None;
    
    let (root_type, valid) = valid_where_optimization(collected_aliases, where_clause)?;
    if valid { remote_where = Some(where_clause.clone()); }

    remote_where
}