use std::ops::ControlFlow;

use sqlparser::ast::Expr;
use sqlparser::ast::Expr::CompoundIdentifier;
use sqlparser::ast::FunctionArg;
use sqlparser::ast::FunctionArgExpr;
use sqlparser::ast::GroupByExpr::Expressions;
use sqlparser::ast::Ident;
use sqlparser::ast::ObjectName;
use sqlparser::ast::ObjectNamePart;
use sqlparser::ast::SelectFlavor::Standard;
use sqlparser::ast::SelectItem::QualifiedWildcard;
use sqlparser::ast::SelectItem::UnnamedExpr;
use sqlparser::ast::SelectItem::Wildcard;
use sqlparser::ast::SetExpr::Select;
use sqlparser::ast::Statement::Query;
use sqlparser::ast::TableFactor;
use sqlparser::ast::TableFunctionArgs;
use sqlparser::ast::Value;
use sqlparser::ast::Value::SingleQuotedString;
use sqlparser::ast::ValueWithSpan;
use sqlparser::ast::helpers::attached_token::AttachedToken;
use sqlparser::ast::{SelectInto, visit_expressions_mut};
use sqlparser::tokenizer::Span;
use sqlparser::tokenizer::Token;
use sqlparser::tokenizer::TokenWithSpan;
use sqlparser::tokenizer::Word;
use sqlparser::{dialect::GenericDialect};
use sqlparser::parser::Parser;

pub mod modality;
pub mod remote_tables;
use crate::interpret::modality::{Modality, evaluate_query_modality, evaluate_table_modality};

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
                
                let mut distilled_select = sqlparser::ast::Select {
                    select_token: AttachedToken(TokenWithSpan {
                        token: Token::Word(Word {
                            value: "SELECT".to_string(),
                            quote_style: None,
                            keyword: sqlparser::keywords::Keyword::SELECT,
                        }),
                        span: Span::empty(),
                    }),
                    optimizer_hints: vec![],
                    distinct: None,
                    select_modifiers: None,
                    top: None,
                    top_before_distinct: false,
                    projection: vec![], // This will be populated.
                    exclude: None,
                    into: None,
                    from: vec![], // This will be populated.
                    lateral_views: vec![],
                    prewhere: None,
                    selection: None,
                    connect_by: vec![],
                    group_by: Expressions(vec![], vec![]),
                    cluster_by: vec![],
                    distribute_by: vec![],
                    sort_by: vec![],
                    having: None,
                    named_window: vec![],
                    qualify: None,
                    window_before_qualify: false,
                    value_table_mode: None,
                    flavor: Standard,
                };
                
                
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

                // Distilling the original table into the OPENQUERY().
                if let TableFactor::Table {name, args, ..} = &mut table.relation {
                    // Changing the table into OPENQUERY
                    let oq_ident = Ident {
                        value: String::from("OPENQUERY"),
                        quote_style: None,
                        span: Span::empty()
                    };
                    let oq_objectnamepart = ObjectNamePart::Identifier(oq_ident);
                    let oq_objectname = ObjectName (vec![oq_objectnamepart]);
                    *name = oq_objectname;
                    
                    // Creating the "[ELEMENTS-READ-ONLY]", and empty "" query arguments.
                    let oq_valuewithspan_servername = ValueWithSpan {
                        value: Value::Number(String::from("[ELEMENTS-READ-ONLY]"), false),
                        span: Span::empty(),
                    };
                    let oq_expr_servername = Expr::Value(oq_valuewithspan_servername);
                    let oq_functionargexpr_servername = FunctionArgExpr::Expr(oq_expr_servername);
                    let oq_functionarg_servername = FunctionArg::Unnamed(oq_functionargexpr_servername);
                    
                    let oq_valuewithspan_query = ValueWithSpan {
                        value: Value::SingleQuotedString(distilled_select.to_string()),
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

                }
                
            } 
            
        }
    }
    
    Some(original_ast[0].to_string())
}
