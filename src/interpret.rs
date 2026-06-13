use std::ops::ControlFlow;

use sqlparser::ast::SelectItem::QualifiedWildcard;
use sqlparser::ast::SelectItem::Wildcard;
use sqlparser::ast::SetExpr::Select;
use sqlparser::ast::Statement::Query;
use sqlparser::ast::Value::SingleQuotedString;
use sqlparser::ast::{SelectInto, visit_expressions_mut};
use sqlparser::{dialect::GenericDialect};
use sqlparser::parser::Parser;

pub mod modality;
pub mod remote_tables;
use crate::interpret::modality::{Modality, evaluate_query_modality};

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
    let dialect = GenericDialect {};
    let mut ast = Parser::parse_sql(&dialect, input).ok()?;

    let query_modality: Modality = evaluate_query_modality(&ast);
    dbg!(&query_modality);
    
    // Escape interpretting if query is either completely local, unknown, or ignored.
    if matches!(query_modality, Modality::Local | Modality::Unknown) || input.contains("-- i:ignore") {
        return None;
    }

    // Interpretting logic begins here. (Only of remote modality, hybrid is unstable).
    //
    // 1.) Determine if the query is a multi-select or not.
    let mut multi_select = false;
    let mut original_select_into: Option<SelectInto> = None;

    if let Query(query) = &mut ast[0] {
        if let Select(select) = &mut *query.body {
            // Capture the query's INSERT INTO value then remove it, it will be used
            // in the final distilled result.
            original_select_into = select.into.clone();
            select.into = None;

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
    
    // 2.) Determine whether the query is using any wildcard projections
    //     and return from an invalid interpretation if so and uses multi-select.
    let mut projects_wildcard = false;
    if let Query(query) = &ast[0] {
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
    if projects_wildcard && multi_select {
        return None;
    }
    
    // 3.) Place the entire remote query safely into an OPENQUERY() and fix the
    //     remote server name parsing.
    let mut distilled = Parser::parse_sql(&dialect, "SELECT * FROM OPENQUERY([ELEMENTS-READ], '')").ok()?;
    let _ = visit_expressions_mut(&mut distilled, |expr| {

        // Find the "[ELEMENTS-READ]" parsed object and remake it properly. (It parses weird).
        if let sqlparser::ast::Expr::Array(elements) = expr {
            let value = sqlparser::ast::Value::Number("ELEMENTS-READ".to_string(), false);
            let value_with_span = value.with_empty_span();
            let fixed_expression = sqlparser::ast::Expr::Value(value_with_span);
            
            *elements = sqlparser::ast::Array {elem: vec![fixed_expression], named: false};            
        }

        // Place the entire remote query into the OPENQUERY() function argument as a string.
        if let sqlparser::ast::Expr::Value(value_with_span) = expr {
            if let SingleQuotedString(string) = &mut value_with_span.value {
                *string = ast[0].to_string().replace("'", "''");
            }
        }
        
        ControlFlow::<()>::Continue(())
    });
    
    // 4.) Set the distilled query to contain the same INSERT INTO as the original query.
    if let Query(query) = &mut distilled[0] {
        if let Select(select) = &mut *query.body {
            select.into = original_select_into;
        }
    }
    
    // println!("{:#?}", &openquery_template[0]);
    Some(distilled[0].to_string())
}
