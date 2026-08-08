use std::ops::ControlFlow;

use sqlparser::ast::Expr::{BinaryOp, CompoundIdentifier};
use sqlparser::ast::{Join, TableFactor, TableWithJoins, VisitMut, visit_expressions, visit_expressions_mut};
use sqlparser::ast::JoinOperator::{*};
use sqlparser::ast::JoinConstraint::On;

/// Linking will retain the join indices that properly join onto each other,
/// returning a `Vec` of the cloned joins retained and all the table aliases used.
///
/// Any join that does not properly join onto another be removed from the
/// `join_indices` and ultimately stay in the original query to be picked
/// up by the next impurity passthrough. 
pub fn linking(from: &TableWithJoins, initial_table: &TableFactor, join_indices: &mut Vec<usize>) -> (Vec<Join>, Vec<String>) {

    // The list of cloned linked joins and alises to populate and return.
    let mut linked_joins: Vec<Join> = vec![];
    let mut collected_aliases: Vec<String> = vec![];
    
    // Push the initial table's alias as the first one.
    if let TableFactor::Table {alias, ..} = initial_table {
        if let Some(a) = alias {
            collected_aliases.push(a.name.to_string());
        }
    }

    // Begin retaining the join indices that fit the linking conditions.    
    join_indices.retain(|i| {
        
        // Find the original join with the from reference provided.
        let join = &from.joins[*i];
        let mut contained_in_collected = false;
        
        match &join.join_operator {
            Join(c)
            | Inner(c) 
            | Left(c) 
            | LeftOuter(c) 
            | Right(c) 
            | RightOuter(c) 
            | FullOuter(c) => {

                // Determine if the join operator contains our initial table's alias.
                // This is fairly limited, but works for now.
                if let On(BinaryOp{left, right, ..}) = c {
                    let _ = visit_expressions(left, |expr| {
                        if let CompoundIdentifier(compound_identifier) = expr {
                            let ident_alias = compound_identifier[0].to_string();
                            if collected_aliases.contains(&ident_alias) {
                                contained_in_collected = true;
                            }
                        }
                        
                        ControlFlow::<()>::Continue(()) 
                    });
                    let _ = visit_expressions(right, |expr| {
                        if let CompoundIdentifier(compound_identifier) = expr {
                            let ident_alias = compound_identifier[0].to_string();
                            if collected_aliases.contains(&ident_alias) {
                                contained_in_collected = true;
                            }
                        }

                        ControlFlow::<()>::Continue(()) 
                    });
                }
            }
            _ => {},
        }
        
        if contained_in_collected {
            linked_joins.push(join.clone());
        
            // If the current table was joined on any collected alias
            // then add the current table's alias to the collected aliases. 
            if let TableFactor::Table {alias, ..} = &join.relation {
                if let Some(a) = alias {
                    collected_aliases.push(a.name.to_string());
                }
            }
        }
        contained_in_collected // Retain the linked indice based on our condition.
    });
    
    (linked_joins, collected_aliases) // Return the collected clones of the joins.
}