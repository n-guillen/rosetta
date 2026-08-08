/* Defining modules */
pub mod modality;
pub mod remote_tables;
pub mod query;
pub mod impurity;
pub mod operation_node;
pub mod variety;

/* Use statements */
use sqlparser::ast::Expr::CompoundIdentifier;
use sqlparser::ast::SelectItem::{self, QualifiedWildcard, UnnamedExpr, Wildcard};
use sqlparser::ast::SetExpr::Select;
use sqlparser::ast::Statement::{self, Query};
use sqlparser::ast::{TableFactor};

pub fn is_multi_select(query: &Statement) -> bool {
    let mut multi_select = false;

    if let Query(query) = query {
        if let Select(select) = &*query.body {

            // If the FROM vector is greater than one before checking for JOINs
            // then set multi_select to true.
            if select.from.len() > 1 {
                multi_select = true;
            } else {
                // Else if there is only one FROM, check the JOINs to determine
                // if anything is being joined or not.
                if select.from[0].joins.len() > 0 {
                    multi_select = true;
                }
            }
        }
    }

    multi_select
}

pub fn uses_complete_aliases(query: &Statement) -> bool {
    let mut uses_complete_aliases = true;

    if let Query(query) = query{
        if let Select(select) = &*query.body {

            // By default use_aliases is set to true, so if any
            // tables or JOINs are found without an alias it will
            // be set to false.
            for table in &select.from {
                if let TableFactor::Table {alias, ..} = &table.relation {
                    if *alias == None {
                        uses_complete_aliases = false;
                    }                    
                }
                
                // Iterate through the JOINs.
                for join in &table.joins {
                    if let TableFactor::Table {alias, ..} = &join.relation {
                        if *alias == None {
                            uses_complete_aliases = false;
                        }
                    }
                }
            }
        }
    }
    
    uses_complete_aliases
}

pub fn uses_wildcard_projection(query: &Statement) -> bool {
    let mut projects_wildcard = false;

    // Iterate through the projected columns
    // and determine if a wildcard is being used.
    if let Query(query) = query {
        if let Select(select) = &*query.body {
            for column in &select.projection {
                if let Wildcard(..) | QualifiedWildcard(..) = column {
                    projects_wildcard = true;        
                }
            }
        }
    }
    
    projects_wildcard
}

pub fn table_alias(table: &TableFactor) -> Option<String> {
    match table {
        TableFactor::Table {alias, ..} => Some(alias.clone()?.name.to_string()),
        _ => None,
    }
}

pub fn collect_projections(projections: &Vec<SelectItem>, target_alias: Option<String>, multi_select: bool) -> Vec<SelectItem> {
    // Iterate through all of the projections in the original query
    // and collect the ones who match the target alias.
    let mut collected: Vec<SelectItem> = vec![];
    for projection in projections {

        // Handling compound identifiers (Ex. alias.column_name)
        if let UnnamedExpr(CompoundIdentifier(compound_identifier)) = projection {
            
            // If the projection comes from the same alias as our table
            // push it into the remote select.
            if Some(compound_identifier[0].to_string()) == target_alias {
                collected.push(projection.clone());
            }
        
        // If the query isn't multi-select allow any identifier.
        // (since technically this is the only table in the query.)
        } else if !multi_select {
            collected.push(projection.clone());
        }
    }
    
    collected
}