use sqlparser::parser::Parser;
use sqlparser::dialect::GenericDialect;
use sqlparser::ast::Expr::CompoundIdentifier;
use sqlparser::ast::SelectItem::{self, QualifiedWildcard, UnnamedExpr, Wildcard};
use sqlparser::ast::SetExpr::Select;
use sqlparser::ast::Statement::{self, Query};
use sqlparser::ast::{Join, TableFactor, TableWithJoins};

pub mod modality;
pub mod remote_tables;
pub mod distill;

use crate::interpret::modality::{Modality};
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
    
    interpreted_chunks.join("\n\n")
}

// Main interpreting functionality.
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
    
    // Begin looping though each table in the FROM and possible JOINs
    // to purify into an OPENQUERY().
    if let Query(query) = &mut original_ast[0] {
        if let Select(select) = &mut *query.body {
            
            // 1.) Start collecting information on which tables to
            //     purify and how.
            let mut purify_pass: Vec<(usize, bool, Vec<usize>, sqlparser::ast::Select)> = vec![]; // from index, include relation, joins index to include, remote select to populate
            for (i, from) in select.from.iter().enumerate() {

                // Determine if we include the from relation or not 
                let from_modality = Modality::from_table(&from.relation);
                let include_relation = matches!(from_modality, Modality::Remote);
                
                // Determine if any joins should be included
                let mut joins_to_include: Vec<usize> = vec![];
                for (i, join) in from.joins.iter().enumerate() {
                    
                    // If the join is remote, indicate it needs to be included.
                    let join_modality = Modality::from_table(&join.relation);
                    if matches!(join_modality, Modality::Remote) { joins_to_include.push(i); }
                }
                
                // Push the collected information if there is a remote table
                // for us to later purify.
                // TODO: This works, and it is fine, but below when collecting
                //       the "remote froms" rustc can't trust our first join.
                if include_relation || joins_to_include.len() > 0 {
                    purify_pass.push((i, include_relation, joins_to_include, empty_select()));
                }
            }
            
            // 2.) Begin creating the purifed pieces of the remote query
            //     that will eventually be used in the created remote select.
            for (purify_index, include_relation, joins_to_include, remote_select) in purify_pass.iter_mut().rev() {
                let original_from = &select.from[*purify_index];
                
                // Since we're pushing TableWithJoins into the vector
                // we must establish a main relation table. In this case
                // the table could either be the original from or the first
                // join in the list to include.
                let (purified_relation, relation_from_join) = if *include_relation {
                    (original_from.relation.clone(), false)
                } else {
                    let first_join = joins_to_include.first()?;
                    (original_from.joins[*first_join].relation.clone(), true) // TODO: Handle this better...
                                                                               //       Right now the compiler can't trust
                                                                               //       that our first join exists, but we
                                                                               //       know that we're iterating on a pass
                                                                               //       specifically because the joins exist.
                                                                               //       (see todo in purify pass logic...)
                };

                let mut purified_joins: Vec<Join> = vec![];
                for (i, join_index) in joins_to_include.iter().enumerate() {
                    // When collecting the joins to bring over, we
                    // specifically want to skip the first join if
                    // our purified_relation was created from
                    // a join.
                    if relation_from_join && i == 0 { continue; } else {
                        purified_joins.push(original_from.joins[*join_index].clone());
                    }
                }

                // Push the reference of the from index we're iterating on along with the purified from
                let purified = TableWithJoins{relation: purified_relation, joins: purified_joins};
                remote_select.from.push(purified);
            }

            // TODO: Add projections, where, group by, order by, etc... 

            // 3.) Purify the table with the remote select as the argument.
            for (from_index, include_relations, joins_to_include, remote_select) in purify_pass.iter() {
                
                // Capture the from indice we'll be applying the purification to.
                let from = &mut select.from[*from_index];
                
                // The specific table we'll be applying the purification to.
                // Depending on the purifaction pass the table may be the
                // from's relation table
                let mut table_to_purify = if *include_relations {
                    &mut from.relation
                
                // Or it may be the first join's relation table.
                } else {
                    let first_join = joins_to_include.first()?;
                    &mut from.joins[*first_join].relation
                };

                // Actually purify the table with the remote select as the query argument.
                if let TableFactor::Table {name, args, ..} = &mut table_to_purify {
                    purify_table(name, args, remote_select.to_string()).ok()?
                }
                
                // Finally after purifying the table, clean up the joins that were included
                // in reverse order to ensure index safety.

                // Be aware if the remote select's from was from the original from's relation
                // or the first join.
                for (i, join_index) in joins_to_include.iter().enumerate().rev() {
                    
                    // If the original from's relation is not included
                    // and the index of the join's were iterating is 0 (the first one)
                    // then skip it. This clearly indicates the remote
                    // select is using the first join as the relation.
                    if !*include_relations && i == 0 {
                        continue;

                    // Else the join is removed (safely as we're in reverse order).
                    } else {
                        from.joins.remove(*join_index);
                    }
                }
                
                // TODO: Clean up where(s), group by(s), order by(s), etc...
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