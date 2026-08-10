use std::ops::ControlFlow;

use sqlparser::ast::Expr::{BinaryOp, CompoundIdentifier};
use sqlparser::tokenizer::Span;
use sqlparser::ast::{Expr, FunctionArg, FunctionArgExpr, Ident, Join, ObjectName, ObjectNamePart, TableFactor, TableFunctionArgs, TableWithJoins, Value, ValueWithSpan, VisitMut, visit_expressions, visit_expressions_mut};
use sqlparser::ast::JoinOperator::{*};
use sqlparser::ast::JoinConstraint::On;

use crate::interpret::modality::Modality;
use crate::interpret::variety::Variety;

#[derive(Debug)]
/// An impurity represents an initial table that needs to be purified
/// along with any `JOIN`s to include with it. This serves as the basis
/// to distilling a query by identifying what exactly needs to be purified.
pub struct Impurity {
    /// An initial table for the purification to happen.
    pub initial_table: InitialTable,
    
    /// The indices of `JOIN`s to be included in the purification.
    pub join_indices: Vec<usize>,
}

#[derive(Debug)]
/// The initial table either originates from the `FROM` of a query or a `JOIN`.
pub enum InitialTable {
    /// Originates from the `FROM`.
    From,
    /// Originates from a `JOIN` with the specific indice.
    Join(usize),
}

impl Impurity {
    /// Passes through a select's `FROM` and returns an optional `Impurity`.
    pub fn from_passthrough(from: &TableWithJoins) -> Option<Impurity> {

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
        
        // If the include_relation is true, then the initial table belongs to the from's relation.
        let initial_table: Option<InitialTable> = if include_relation {
            Some(InitialTable::From)
            
        // Else include_relation is false and join_indices is populated,
        // meaning the initial table belongs to a join's relation.
        } else if join_indices.len() > 0 {
            // Remove join from join_indices as it will be the main relation.
            let first_index = join_indices.remove(0);
            Some(InitialTable::Join(first_index))
        
        // Otherwise there is no initial table.
        } else { None };

        // Return the impurity if found, or None.
        let Some(initial_table) = initial_table else { return None };
        Some(Impurity {initial_table, join_indices})
    }

    /// Returns a mutable reference to the impurity's initial table with the provided `FROM`.
    //  TO-DO: The join indice is technically unsafe, consider Result<T, E> or Option<T> return type.
    pub fn initial_table_mut_ref<'a>(&self, from: &'a mut TableWithJoins) -> &'a mut TableFactor {
        match self.initial_table {
            InitialTable::From => &mut from.relation,
            InitialTable::Join(i) => &mut from.joins[i].relation,
        }
    }
}

/// Linking will retain the join indices that properly join onto each other,
/// returning a `Vec` of the cloned joins retained along with the select variety.
///
/// Any join that does not properly join onto another be removed from the
/// `join_indices` and ultimately stay in the original query to be picked
/// up by the next impurity passthrough. 
//  TO-DO: Consider returning Result<T, E> for specific errors.
pub fn linking(from: &TableWithJoins, initial_table: &TableFactor, join_indices: &mut Vec<usize>) -> (Vec<Join>, Variety<Option<String>, String>) {

    // The list of cloned linked joins and alises to populate and return.
    let mut linked_joins: Vec<Join> = vec![];
    let mut collected_aliases: Vec<String> = vec![];
    
    // Push the initial table's alias as the first one.
    let initial_alias = if let TableFactor::Table {alias, ..} = &initial_table {
        if let Some(a) = alias {
            let alias_string = &a.name.value;
            
            // Push the initial alias into the collected aliases for linking on joins.
            // Then assign the value of this as the initial alias string.
            collected_aliases.push(alias_string.clone());
            Some(alias_string.clone())

        } else { None }
    } else { None };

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
    
    // Determine the select variety based on collected joins.
    let select_variety = match collected_aliases.len() {
        
        // If there is between nothing and one alias, it is the initial singluar table.
        // Otherwise anything else means mulitple tables.
        0..=1 => Variety::Single(initial_alias),
        _    => Variety::Multiple(collected_aliases),
    };

    (linked_joins, select_variety)
}

/// An alias shadow contains a shared index for a group of alises to be shadowed under.
pub struct AliasShadow {
    /// The shared index.
    pub index: String,
    
    /// The `Vec` of string aliases to shadow under the one index.
    pub aliases: Vec<String>,
}

impl AliasShadow {
    /// Easily create an alias shadow from a `usize` type index.
    pub fn from_index(index: usize, aliases: Vec<String>) -> AliasShadow {
        let index = String::from("as__".to_owned() + &index.to_string());
        AliasShadow { index, aliases }
    }

    /// Easily apply the alias shadow to any type that implements the `VisitMut` trait.
    // TODO: Return a Result<T, E>.
    // TODO: Exclude subqueries aliases from being shadowed.
    pub fn apply_to<V>(&self, query: &mut V)
    where
        V: VisitMut
    {
        let _ = visit_expressions_mut(query, |expr| {

            // (only handling compound identifiers...)
            if let CompoundIdentifier(compound_identifier) = expr {
                if *&self.aliases.contains(&compound_identifier[0].value) {
                    compound_identifier[0].value = self.index.clone();
                }
            }
            ControlFlow::<()>::Continue(())
        });
    }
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