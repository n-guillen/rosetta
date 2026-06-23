use sqlparser::parser::Parser;
use sqlparser::dialect::GenericDialect;
use sqlparser::ast::Expr::CompoundIdentifier;
use sqlparser::ast::SelectItem::{QualifiedWildcard, UnnamedExpr, Wildcard};
use sqlparser::ast::SetExpr::Select;
use sqlparser::ast::Statement::Query;
use sqlparser::ast::{TableFactor};

pub mod modality;
pub mod remote_tables;
pub mod distill;

use crate::interpret::modality::{Modality, evaluate_query_modality, evaluate_table_modality};
use crate::interpret::distill::{empty_select, purify_table};

// Chunks the input text and interprets per-chunk.
pub fn chunk_and_interpret(input: String) -> String {
    
    // Delimiting by semi-colons (prerequisite).
    let source_chunks: Vec<&str> = input.split_inclusive(";").collect();
    let mut interpreted_chunks: Vec<String> = vec![];
    
    for chunk in source_chunks {
        // Attempt to interpret the chunk
        let interpreted = interpret(chunk);
        
        // It will either be of Some() interpretation or None
        match interpreted {
            Some(i) => interpreted_chunks.push(i),
            None => interpreted_chunks.push(chunk.to_string()),
        }
    }
    
    interpreted_chunks.join(";\n")
}

// Main interpreting functionality.
pub fn interpret(input: &str) -> Option<String> {
    // Create an AST for the original input
    let mut original_ast = Parser::parse_sql(&GenericDialect {}, input).ok()?;
    let query_modality: Modality = evaluate_query_modality(&original_ast);
    dbg!(&query_modality);
    
    // Escape interpretting if query is either completely local, unknown, or ignored.
    if matches!(query_modality, Modality::Local | Modality::Unknown) || input.contains("-- i:ignore") {
        return None;
    }

    // Determine if the query is a multi-select or not.
    let multi_select      = is_multi_select(&original_ast[0]);          dbg!(multi_select);
    let uses_aliases      = uses_complete_aliases(&original_ast[0]);    dbg!(uses_aliases);
    let projects_wildcard = uses_wildcard_projection(&original_ast[0]); dbg!(projects_wildcard);

    // If the query isn't using complete aliases or it is using a wildcard (*)
    // while being multi-select, we can't guarentee saftey and have to return.
    if (!uses_aliases | projects_wildcard) && multi_select { return None; }
    
    // Begin looping though each table in the FROM and possible JOINs
    // to purify into an OPENQUERY().
    if let Query(query) = &mut original_ast[0] {
        if let Select(select) = &mut *query.body {

            // Iterate through each table in the FROM and evaluate
            // the table's modality.
            for table in select.from.iter_mut() {
                
                // If the table isn't of remote modality, continue.
                let table_modality = evaluate_table_modality(&table.relation);
                if !matches!(table_modality, Modality::Remote) {continue;}
                
                let mut remote_select = empty_select();
                
                // Capture the current alias of the table we're on...
                let current_alias = if let TableFactor::Table {alias, ..} = &table.relation {
                    match alias {
                        Some(a) => a.name.to_string(),
                        None => "".to_string(),
                    }
                } else {"".to_string()};
                dbg!(&current_alias);
                
                // Iterate through all of the projections in the original query
                // and collect the ones who belong to this table.
                for projection in &select.projection {
                    
                    // Currently only handling compound identifiers (Ex. alias.column_name)
                    if let UnnamedExpr(CompoundIdentifier(compound_identifier)) = projection {
                        
                        // If the projection comes from the same alias as our table
                        // push it into the remote select.
                        if compound_identifier[0].to_string() == current_alias {
                            remote_select.projection.push(projection.clone());
                        }
                    
                    // Wildcards are also allowed to be collected if this query isn't multi-select.
                    } else if let Wildcard(..) | QualifiedWildcard(..) = projection && !multi_select {
                        remote_select.projection.push(projection.clone());
                    }
                }
                
                // Create the remote table and link any JOINs.
                let mut remote_table = table.clone();
                remote_table.joins = vec![];

                // The linking process will determine which JOINs
                // from the original query will be (re)moved into
                // the remote table query.
                table.joins.retain(|j| {
                    
                   // It isn't the most robust, any remote table will be included.
                   if matches!(evaluate_table_modality(&j.relation), Modality::Remote) {
                       remote_table.joins.push(j.clone());
                       false
                   } else {
                       true
                   }
                });
                remote_select.from.push(remote_table);

                // Purifying the original table into the OPENQUERY().
                if let TableFactor::Table {name, args, ..} = &mut table.relation {
                    purify_table(name, args, remote_select.to_string()).ok()?;
                }
                
            } 
            
        }
    }
    
    Some(original_ast[0].to_string())
}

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
