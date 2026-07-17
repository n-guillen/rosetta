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

#[derive(Debug)]
pub struct OperationNode {
    valid: Option<Valid>,
    expression: Expr,
    r#type: OperationType,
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
        
        // Only creating nodes from BinaryOp expressions at the moment. # TODO: Create from nested & in lists.
        let BinaryOp { left, op, right } = expression else { return None; };
        let r#type = OperationType::from_op(&op)?;
        
        // Recursively collect children until the end of the operation tree.
        let mut children = vec![];
        let left_child = OperationNode::from_expression(left, Some(Side::Left));
        let right_child = OperationNode::from_expression(right, Some(Side::Right));
        
        // Only add the children if they're both nodes.
        if let (Some(l), Some(r)) = (left_child, right_child) { children.push(l); children.push(r); }

        // Default returning valid as None (as it is unknown at this point).
        let valid = None;
        Some(OperationNode {expression: expression.clone(), r#type, side, children, valid})
    }

    pub fn is_valid(&mut self, collected_aliases: &Vec<String>) {
    
        // Determine if the operation is a valid optimization uniquely for True and Group variants.
        let mut valid: Valid = Valid::Invalid;
        if let OperationType::TrueOperation = &self.r#type {
            
            if let BinaryOp { left, right, .. } = &self.expression {
                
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