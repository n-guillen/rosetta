use std::ops::ControlFlow;
use std::ptr::read_unaligned;

use sqlparser::ast::Expr::{BinaryOp, CompoundIdentifier, Value};
use sqlparser::tokenizer::Span;
use sqlparser::ast::{BinaryOperator, Expr, FunctionArg, FunctionArgExpr, Ident, Join, ObjectName, ObjectNamePart, TableFactor, TableFunctionArgs, TableWithJoins, VisitMut, visit_expressions, visit_expressions_mut};
use sqlparser::ast::JoinOperator::{*};
use sqlparser::ast::JoinConstraint::On;
use sqlparser::ast::BinaryOperator::{Gt, Lt, GtEq, LtEq, Eq, NotEq, And, Or};

#[derive(Debug)]
pub enum Operation {
    TrueOperation(Expr),
    GroupOperation(BinaryOperator),
}

impl Operation {
    pub fn from_expression(expression: &Expr) -> Option<Operation> {
        
        // The most common expression will be a BinaryOp variant.
        if let BinaryOp {op, ..} = expression {

            // Determine if the operator is true or group variant
            // based off of the various different operators.
            match op {
                Eq | NotEq | Gt | Lt | GtEq | LtEq => { 
                    return Some(Operation::TrueOperation(expression.clone()));
                },
                op@ (And | Or) => {
                    return Some(Operation::GroupOperation(op.clone()));
                },
                _ => { return None; }
            }
        
        // Otherwise the expression isn't of any recognized operation.
        } else {
            return None;
        }
    }
}

#[derive(Debug)]
pub struct OperationNode {
    valid: Option<Valid>,
    operation: Operation,
    side: Option<Side>,
    children: Vec<OperationNode>,
}

#[derive(Debug, PartialEq)]
pub enum Valid {
    Valid,
    Split(Side),
    Invalid,
}

#[derive(Debug, PartialEq)]
pub enum Side {
    Left,
    Right,
}

impl OperationNode {
    pub fn from_expression(expression: &Expr, side: Option<Side>) -> Option<OperationNode> {
        // TO-DO: Make the from_expression return a nested bool
        let operation = Operation::from_expression(&expression)?;
        
        // If the expression is a grouping operation, recursively collect
        // children until the end of the operation tree.
        let mut children = vec![];
        if let (Operation::GroupOperation(_), BinaryOp {left, right, ..}) = (&operation, expression) {
            let left_child = OperationNode::from_expression(left, Some(Side::Left));
            let right_child = OperationNode::from_expression(right, Some(Side::Right));
            
            // Only add the children if they're both nodes.
            if let (Some(l), Some(r)) = (left_child, right_child) { children.push(l); children.push(r); }

        }

        // Default returning valid as None (as it is unknown at this point).
        let valid = None;
        Some(OperationNode {operation, side, children, valid})
    }

    pub fn is_valid(&mut self, collected_aliases: &Vec<String>) {
    
        // Determine if the operation is a valid optimization uniquely for True and Group variants.
        let mut valid: Valid = Valid::Invalid;
        if let Operation::TrueOperation(expression) = &self.operation {
            
            if let BinaryOp { left, right, .. } = expression {
                
                // If this is a true operation (a non-grouping op) then determine
                // if a compound identifier's alias is contained in the provided
                // collected_aliases, meaning it is a potential optimization.
                valid = match (&**left, &**right) {
                    
                    // Checking if the compound identifier is being operated
                    // against a hardcoded value (ignored) and if the alias
                    // is contained in our collected aliases.
                    (CompoundIdentifier(c), Value(..)) |
                    (Value(..), CompoundIdentifier(c)) => {if collected_aliases.contains(&c[0].to_string()) {Valid::Valid} else {Valid::Invalid}},
                    _ => {Valid::Invalid},
                };
                
            }
        } else if let Operation::GroupOperation(op) = &self.operation {
            
            // Safely mutably iterate through the children to bind the left and right child.
            let mut iter = self.children.iter_mut();
            let left_child = iter.next();
            let right_child = iter.next();

            // Recursively validate the children until the end of the operation tree.
            let (Some(left), Some(right)) = (left_child, right_child) else { return (); };
            if left.valid.is_none() {left.is_valid(collected_aliases);}
            if right.valid.is_none() {right.is_valid(collected_aliases);}
            
            // Now that the children have been validated, do the same for this group operation node.
            let (Some(left_valid), Some(right_valid)) = (left.valid.as_ref(), right.valid.as_ref()) else { return (); };
            if let BinaryOperator::And = op {

                // An AND operator can be split if only one side is valid.
                // TO-DO: Exhaust split variants.
                valid = match (left_valid, right_valid) {
                    (Valid::Valid, Valid::Valid) => Valid::Valid,
                    (Valid::Valid, Valid::Invalid) => Valid::Split(Side::Left),
                    (Valid::Invalid, Valid::Valid) => Valid::Split(Side::Right),
                    _ => Valid::Invalid,
                }

            } else if let BinaryOperator::Or = op {

                // An OR operator can only be valid if both sides are, anything else is invalid.
                valid = match (left_valid, right_valid) {
                    (Valid::Valid, Valid::Valid) => Valid::Valid,
                    _ => Valid::Invalid,
                }

            }

        }
        
        self.valid = Some(valid);
    }
}


pub fn optimize_where(selection: &mut Option<Expr>, collected_aliases: &Vec<String>, joins: &mut Vec<Join>) -> Option<Expr> {
    let mut where_clause = selection.as_mut()?;
    let mut remote_where: Option<Expr> = None;
    
    let mut root = OperationNode::from_expression(where_clause, None)?;
    root.is_valid(collected_aliases);
    dbg!(&root);

    remote_where
}