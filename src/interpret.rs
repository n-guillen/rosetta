use sqlparser::parser::Parser;
use sqlparser::dialect::GenericDialect;
use sqlparser::ast::{FunctionArg, FunctionArgExpr, Ident, ObjectName, ObjectNamePart};
use sqlparser::ast::{Expr, Expr::CompoundIdentifier};
use sqlparser::ast::SelectItem::{QualifiedWildcard, UnnamedExpr, Wildcard};
use sqlparser::ast::SetExpr::Select;
use sqlparser::ast::Statement::Query;
use sqlparser::ast::{TableFactor, TableFunctionArgs};
use sqlparser::ast::{Value, ValueWithSpan};
use sqlparser::tokenizer::Span;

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
    let mut multi_select = false;
    if let Query(query) = &mut original_ast[0] {
        if let Select(select) = &mut *query.body {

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
    dbg!(multi_select);
    
    // Determine whether the query is using any wildcard projections.
    let mut projects_wildcard = false;
    if let Query(query) = &original_ast[0] {
        if let Select(select) = &*query.body {
            for column in &select.projection {
                if let Wildcard(..) | QualifiedWildcard(..) = column {
                    projects_wildcard = true;        
                }
            }
        }
    }
    dbg!(projects_wildcard);
    
    // If the original query is using a wildcard (*) with multiple tables
    // being selected from, we can't guarentee saftey due to ambiguous columns.
    if projects_wildcard && multi_select { return None; }
    
    // Begin looping though each table in the FROM and possible JOINs
    // to distill into an OPENQUERY().
    if let Query(query) = &mut original_ast[0] {
        if let Select(select) = &mut *query.body {

            // Iterate through each table in the FROM and evaluate
            // the table's modality.
            for table in select.from.iter_mut() {
                
                // If the table isn't of remote modality, continue.
                let table_modality = evaluate_table_modality(&table.relation);
                if !matches!(table_modality, Modality::Remote) {continue;}
                
                let mut distilled_select = empty_select();
                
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
                        // push it into the distilled select.
                        if compound_identifier[0].to_string() == current_alias {
                            distilled_select.projection.push(projection.clone());
                        }
                    
                    // Wildcards are also allowed to be collected if this query isn't multi-select.
                    } else if let Wildcard(..) | QualifiedWildcard(..) = projection && !multi_select {
                        distilled_select.projection.push(projection.clone());
                    }
                }
                
                // Take the original table and distill it to only contain
                // remote tables inside the JOINs.
                let mut distilled_table = table.clone();
                distilled_table.joins = vec![];

                table.joins.retain(|j| {
                   if matches!(evaluate_table_modality(&j.relation), Modality::Remote) {
                       distilled_table.joins.push(j.clone());
                       false
                   } else {
                       true
                   }
                });
                distilled_select.from.push(distilled_table);

                // Purifying the original table into the OPENQUERY().
                if let TableFactor::Table {name, args, ..} = &mut table.relation {
                    purify_table(name, args, distilled_select.to_string()).ok()?;
                }
                
            } 
            
        }
    }
    
    Some(original_ast[0].to_string())
}
