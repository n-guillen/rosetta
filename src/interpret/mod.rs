/* Defining modules */
pub mod modality;
pub mod remote_tables;
pub mod query;
pub mod variety;

/* Use statements */
use sqlparser::parser::Parser;
use sqlparser::dialect::GenericDialect;
use sqlparser::ast::Expr::CompoundIdentifier;
use sqlparser::ast::SelectItem::{self, QualifiedWildcard, UnnamedExpr, Wildcard};
use sqlparser::ast::SetExpr::Select;
use sqlparser::ast::Statement::{self, Query};
use sqlparser::ast::{TableFactor, TableWithJoins};
use crate::interpret::modality::{Modality};
use crate::distill::empty::{empty_select};
use crate::distill::purify::{AliasShadow, Impurity, linking, to_openquery};
use crate::distill::optimize::r#where::{optimize_where};

/* Interpration entrypoint
 *
 * This serves as the entrypoint for interpretting and distilling the SQL query. */

/// Chunks the input text and interprets per-chunk.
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
    
    interpreted_chunks.join("\n\n")
}

/// Returns the successfully distilled SQL query, or `None` if failed.
//  TO-DO: This needs to return Result<T, E> with error types.
pub fn interpret(input: &str) -> Option<String> {
    // Create an AST for the original input
    let mut original_ast = Parser::parse_sql(&GenericDialect {}, input).ok()?;
    let query_modality: Modality = Modality::from_query(&original_ast);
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
    
    // Begin purifying the query until it is completely distilled.
    if let Query(query) = &mut original_ast[0] {
        if let Select(select) = &mut *query.body {
            
            // Loop the select through purification until it is of local modality.
            // (limited to 10 passes.) TODO: Improve looping clarity.
            let mut purify_index: usize = 0;
            while !matches!(Modality::from_query(select), Modality::Local) && purify_index <= 10 {
                let select_reference = select.clone(); // Cloned select to avoid borrowing conflict.
                let mut alias_shadows: Vec<AliasShadow> = vec![];

                // Iterate through each from and handle impurities.
                for (i, from) in select.from.iter_mut().enumerate() {
                    let from_reference = &select_reference.from[i];
    
                    if let Some(mut impurity) = Impurity::from_passthrough(from) {
                        // TODO: Handle minimum projection, subqueries, etc...
                        // Creating an empty select for the purified remote query.
                        let mut remote_select = empty_select();
                        let relation = impurity.initial_table_mut_ref(from).clone();
                        
                        // Perform linking to identify remote joins to be included and cleaned up from original query (removed).
                        let (mut joins, collected_aliases) = linking(from_reference, &relation, &mut impurity.join_indices);
                        for join_index in impurity.join_indices.iter().rev() { from.joins.remove(*join_index); }
                        
                        // Apply where optimizations to remote query and clean up the original if applicable.
                        if let Some((remote_selection, local_selection)) = optimize_where(&select.selection, &collected_aliases, &mut joins) {
                            remote_select.selection = remote_selection;
                            select.selection        =  local_selection;
                        }
                        
                        // Purify the initial table after pushing the relation & joins into the remote query.
                        remote_select.from.push(TableWithJoins{relation, joins});
                        if let TableFactor::Table {name, args, alias, ..} = impurity.initial_table_mut_ref(from) {
                            let _ = to_openquery(name, args, remote_select.to_string());
    
                            // If more than one alias was collected, push an alias shadow
                            // and modify the initial table's alias.
                            if collected_aliases.len() > 1 {
                                let alias_shadow = AliasShadow::from_index(purify_index, collected_aliases);
                                if let Some(a) = alias { a.name.value = alias_shadow.index.clone(); }

                                alias_shadows.push(alias_shadow);
                            }
                        }

                    }
                }

                // Perform alias shadowing on the collected alises.
                for shadow in alias_shadows.iter() {
                    shadow.apply_to(select);
                }
            
                purify_index += 1;
            }

        }
    }
    
    // Pretty printing the SQL format.
    Some(format!("{:#}", original_ast[0]))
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