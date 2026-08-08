/* Defining modules */
pub mod helpers;
pub mod linking;
pub mod alias_shadow;
pub mod optimize;

/* Use statements */
use sqlparser::parser::Parser;
use sqlparser::dialect::GenericDialect;
use sqlparser::ast::SetExpr::Select;
use sqlparser::ast::Statement::Query;
use sqlparser::ast::{TableFactor, TableWithJoins};
use crate::interpret::modality::{Modality};
use crate::interpret::impurity::{Impurity};
use crate::distill::helpers::{empty_select, to_openquery};
use crate::distill::linking::{linking};
use crate::distill::alias_shadow::{AliasShadow};
use crate::distill::optimize::r#where::{optimize_where};
use crate::interpret::helpers::{is_multi_select, uses_complete_aliases, uses_wildcard_projection};

/* Distilling entrypoint
 *
 * This serves as the entrypoint for interpretting and distilling the SQL query. */

/// Chunks the input text and distills per-chunk.
pub fn chunk_and_distill(input: String) -> String {
    
    // Delimiting by semi-colons (prerequisite).
    let source_chunks: Vec<&str> = input.split_inclusive(";").collect();
    let mut distilled_chunks: Vec<String> = vec![];
    
    for chunk in source_chunks {
        // Attempt to interpret the chunk
        let distilled = distill(chunk);
        
        // It will either be of Some() interpretation or None
        match distilled {
            Some(i) => distilled_chunks.push(i),
            None => distilled_chunks.push(chunk.to_string()),
        }
    }
    
    distilled_chunks.join("\n\n")
}

/// Returns the successfully distilled SQL query, or `None` if failed.
//  TO-DO: This needs to return Result<T, E> with error types.
pub fn distill(input: &str) -> Option<String> {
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