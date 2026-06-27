use std::ops::ControlFlow;

use sqlparser::ast::Expr::{BinaryOp, CompoundIdentifier};
use sqlparser::tokenizer::Span;
use sqlparser::ast::{Expr, FunctionArg, FunctionArgExpr, Ident, Join, ObjectName, ObjectNamePart, TableFactor, TableFunctionArgs, TableWithJoins, Value, ValueWithSpan, visit_expressions};
use sqlparser::ast::JoinOperator::{*};
use sqlparser::ast::JoinConstraint::On;

use crate::interpret::modality::Modality;

#[derive(Debug)]
/// An impurity represents an initial table that needs to be purified
/// along with any `JOIN`s to include with it. This serves as the basis
/// to distilling a query by identifying what exactly needs to be purified.
pub struct Impurity<'a> {
    /// An initial table for the purification to happen.
    ///
    /// **Note:** This is a mutable reference `&mut` to the table
    /// that will be purified, keep in mind the lifetime.
    pub initial_table: &'a mut TableFactor,
    
    /// The indices of `JOIN`s to be included in the purification.
    pub join_indices: Vec<usize>,
}

impl<'a> Impurity<'a> {
    /// Passes through a select's `FROM` and returns an optional `Impurity`.
    pub fn from_passthrough(from: &mut TableWithJoins) -> Option<Impurity> {

        // Determine if we include the from relation or not 
        let from_modality = Modality::from_table(&from.relation);
        let include_relation = matches!(from_modality, Modality::Remote);
        
        // Determine if any joins should be included
        let mut join_indices: Vec<usize> = vec![];
        for (i, join) in from.joins.iter().enumerate() {
            
            // Any remote joins are considered impure, and will later
            // be refined by the linking process if they should be
            // included in the remote query or not.
            let join_modality = Modality::from_table(&join.relation);
            if matches!(join_modality, Modality::Remote) { join_indices.push(i); }
        }
        
        // Create a mutable reference to the initial table.
        let initial_table: Option<&mut TableFactor> = if include_relation {
            Some(&mut from.relation)
        } else if join_indices.len() > 0 {
            let first_index = join_indices.remove(0);
            Some(&mut from.joins[first_index].relation)
        } else {
            None
        };

        // Return the impurity if found, or None.
        if let Some(initial_table) = initial_table {
            Some(Impurity {initial_table, join_indices})
        } else {
            None
        }
    }
}

/// Linking will retain the join indices that follow certain conditions
/// and also return a `Vec<Join>` for convenience.
///
/// Anything that does not fit these conditions will be removed from the
/// `join_indices` and ultimately stay in the original query to be picked
/// up by the next impurity passthrough. 
pub fn linking(from: &TableWithJoins, initial_table: &TableFactor, join_indices: &mut Vec<usize>) -> Vec<Join> {

    // The list of cloned linked joins to populate and return.
    let mut linked_joins: Vec<Join> = vec![];
    
    // TODO: Clean up this if let...
    // Set the first alias to be our initial table.
    // (using Option<> for safety.)
    let mut alias = if let TableFactor::Table {alias, ..} = initial_table {
        if let Some(a) = alias {
            Some(a.name.to_string())
        } else {
            None
        }
    } else {
        None
    };

    // Begin retaining the join indices that fit the linking conditions.    
    join_indices.retain(|i| {
        
        // Find the original join with the from reference provided.
        let join = &from.joins[*i];
        let mut contains_initial_alias = false;
        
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
                            if let Some(a) = &alias {
                                if *a == compound_identifier[0].to_string() {
                                    contains_initial_alias = true;
                                }
                            }
                        }
                        
                        ControlFlow::<()>::Continue(()) 
                    });
                    let _ = visit_expressions(right, |expr| {
                        if let CompoundIdentifier(compound_identifier) = expr {
                            if let Some(a) = &alias {
                                if *a == compound_identifier[0].to_string() {
                                    contains_initial_alias = true;
                                }
                            }
                        }

                        ControlFlow::<()>::Continue(()) 
                    });
                }
            }
            _ => {},
        }
        
        // If the join contains alias push it and
        // set the new alias value for the next join.
        if contains_initial_alias {
            linked_joins.push(join.clone());
        
            // TODO: Clean up this if let...
            alias = if let TableFactor::Table {alias, ..} = &join.relation {
                if let Some(a) = alias {
                    Some(a.name.to_string())
                } else {
                    None
                }
            } else {
                None
            }
        }
        contains_initial_alias // Retain the linked indice based on our condition.
    });
    
    linked_joins // Return the collected clones of the joins.
}

pub fn to_openquery(name: &mut ObjectName, args: &mut Option<TableFunctionArgs>, remote_query: String) -> Result<(), Box<dyn std::error::Error>> {
    // Changing the table into OPENQUERY
    let oq_ident = Ident {
        value: String::from("OPENQUERY"),
        quote_style: None,
        span: Span::empty()
    };
    let oq_objectnamepart = ObjectNamePart::Identifier(oq_ident);
    let oq_objectname = ObjectName (vec![oq_objectnamepart]);
    *name = oq_objectname;

    // Creating the "[ELEMENTS-READ-ONLY]" and populating the remote query
    let oq_valuewithspan_servername = ValueWithSpan {
        value: Value::Number(String::from("[ELEMENTS-READ-ONLY]"), false),
        span: Span::empty(),
    };
    let oq_expr_servername = Expr::Value(oq_valuewithspan_servername);
    let oq_functionargexpr_servername = FunctionArgExpr::Expr(oq_expr_servername);
    let oq_functionarg_servername = FunctionArg::Unnamed(oq_functionargexpr_servername);

    let oq_valuewithspan_query = ValueWithSpan {
        value: Value::SingleQuotedString(remote_query), // The remote query!
        span: Span::empty(),
    };
    let oq_expr_query = Expr::Value(oq_valuewithspan_query);
    let oq_functionargexpr_query = FunctionArgExpr::Expr(oq_expr_query);
    let oq_functionarg_query = FunctionArg::Unnamed(oq_functionargexpr_query);

    let oq_tablefunctionargs = TableFunctionArgs {
        args: vec![oq_functionarg_servername, oq_functionarg_query],
        settings: None,
    };
    *args = Some(oq_tablefunctionargs);

    Ok(())
}