use std::{ops::ControlFlow, vec};
use sqlparser::{ast::{Expr::{self, CompoundIdentifier, Identifier}, Ident, OrderBy, SelectItem::{self, QualifiedWildcard, Wildcard}, SelectItemQualifiedWildcardKind::{self, ObjectName}, TableWithJoins, Visit, visit_expressions}, tokenizer::Span};
use crate::interpret::variety::Variety;

pub fn optimize_projection(select_variety: &Variety<Option<String>, String>, projections: &Vec<SelectItem>, selection: &TableWithJoins, where_clause: &Option<Expr>, order_by: &Option<OrderBy>) -> Result<(Vec<SelectItem>, Variety<Option<String>, String>), ()> {
    
    let mut minimum_projections: Vec<SelectItem> = vec![];
    let mut projection_tracking: Vec<String> = vec![];
    let mut alias_tracking: Vec<String> = vec![];

    minimum_projections.extend(collect_projections(projections,  select_variety, &mut projection_tracking, &mut alias_tracking));
    minimum_projections.extend(collect_projections(selection,    select_variety, &mut projection_tracking, &mut alias_tracking));
    minimum_projections.extend(collect_projections(where_clause, select_variety, &mut projection_tracking, &mut alias_tracking));
    minimum_projections.extend(collect_projections(order_by,     select_variety, &mut projection_tracking, &mut alias_tracking));
    
    let maximum_projection = projects_wildcard(projections, select_variety);
    // dbg!(&alias_tracking);
    // dbg!(&maximum_projection);
    
    let projection_variety = if let Some(Variety::Single(alias)) = &maximum_projection {
        match alias {
            Some(qualified_alias) => {

                if alias_tracking.is_empty() || alias_tracking.len() == 1 && alias_tracking[0] == *qualified_alias {
                    Variety::Single(Some(qualified_alias.clone()))
                } else {
                    return Err(());
                }

            },
            None => {
                if let Variety::Single(_) = select_variety {
                    Variety::Single(None)
                } else {
                    return Err(());
                }
            },
        }
    } else if let Some(Variety::Multiple(_)) = &maximum_projection {
        return Err(());
    } else {
        match alias_tracking.len() {
            0 => Variety::Single(None),
            1 => Variety::Single(Some(alias_tracking[0].clone())),
            _     => Variety::Multiple(alias_tracking),
        }
    };

    let maximum_projections: Vec<SelectItem> = if let Some(maximum) = maximum_projection {
        match maximum {
            Variety::Single(None) => vec![SelectItem::Wildcard(sqlparser::ast::WildcardAdditionalOptions { wildcard_token: sqlparser::ast::helpers::attached_token::AttachedToken(sqlparser::tokenizer::TokenWithSpan { token: sqlparser::tokenizer::Token::Ampersand, span: sqlparser::tokenizer::Span::empty() }), opt_ilike: None, opt_exclude: None, opt_except: None, opt_replace: None, opt_rename: None, opt_alias: None })],
            Variety::Single(Some(alias)) => vec![SelectItem::QualifiedWildcard(SelectItemQualifiedWildcardKind::Expr(Expr::Identifier(Ident{value: alias.clone(), quote_style: None, span: Span::empty()})), sqlparser::ast::WildcardAdditionalOptions { wildcard_token: sqlparser::ast::helpers::attached_token::AttachedToken(sqlparser::tokenizer::TokenWithSpan { token: sqlparser::tokenizer::Token::Ampersand, span: sqlparser::tokenizer::Span::empty() }), opt_ilike: None, opt_exclude: None, opt_except: None, opt_replace: None, opt_rename: None, opt_alias: None })],
            _ => vec![],
        }
    } else {
        vec![]
    };

    if !maximum_projections.is_empty() {
        Ok((maximum_projections, projection_variety))
    } else {
        Ok((minimum_projections, projection_variety))
    }
}

pub fn projects_wildcard(projections: &Vec<SelectItem>, select_variety: &Variety<Option<String>, String>) -> Option<Variety<Option<String>, String>> {
    let mut qualified_wildcards = vec![];

    // Iterate through the projected columns
    // and determine if a wildcard is being used.
    for column in projections {
        match column {
            Wildcard(_) => return Some(Variety::Single(None)),

            QualifiedWildcard(ObjectName(object_name), ..) => {
                let qualified_alias = object_name.0[0].to_string();

                if let Variety::Single(Some(alias)) = select_variety {
                    if qualified_alias == *alias { qualified_wildcards.push(qualified_alias); }

                } else if let Variety::Multiple(collected_aliases) = select_variety {
                    if collected_aliases.contains(&qualified_alias) { qualified_wildcards.push(qualified_alias); }
                }
            },
            _ => {},
        }
    }
    
    match qualified_wildcards.len() {
        0 => None,
        1 => Some(Variety::Single(Some(qualified_wildcards[0].clone()))),
        _ => Some(Variety::Multiple(qualified_wildcards)),
    }
}

pub fn collect_projections<V>(query: &V, select_variety: &Variety<Option<String>, String>, projection_tracking: &mut Vec<String>, alias_tracking: &mut Vec<String>) -> Vec<SelectItem> 
where V: Visit {
    
    let mut collected: Vec<SelectItem> = vec![];

    match select_variety {

        Variety::Single(None) => {
            
            let _ = visit_expressions(query, |expr| {
            
                // Handling any identifiers.
                if let Identifier(_) = expr {
                    let select_item = SelectItem::UnnamedExpr(expr.clone());
                    let select_item_string = select_item.to_string();
                    
                    // If select item doesn't already exist in minimum projections add it.
                    if !projection_tracking.contains(&select_item_string) {
                        projection_tracking.push(select_item.to_string());
                        collected.push(select_item);
                    }
                }
                ControlFlow::<()>::Continue(())
            });

        }
        
        Variety::Single(Some(alias)) => {
            
            let _ = visit_expressions(query, |expr| {
                // Handling compound identifiers (Ex. alias.column_name)
                if let CompoundIdentifier(compound_identifier) = expr {
                    
                    // If the projection comes from the same alias as our table
                    // push it into the remote select.
                    if compound_identifier[0].to_string() == *alias {
                        let select_item = SelectItem::UnnamedExpr(expr.clone());
                        let select_item_string = select_item.to_string();
                        
                        // If select item doesn't already exist in minimum projections add it.
                        if !projection_tracking.contains(&select_item_string) {
                            projection_tracking.push(select_item.to_string());
                            collected.push(select_item);
                        }
                        // If alias doesn't already exist in alias tracking add it.
                        if !alias_tracking.contains(&alias) {
                            alias_tracking.push(alias.clone());
                        }
                    }
                
                }
                ControlFlow::<()>::Continue(())
            });

        },

        Variety::Multiple(collected_aliases) => {

            let _ = visit_expressions(query, |expr| {
                
                // Handling multiple different compound identifiers (Ex. alias.column_name)
                for alias in collected_aliases {
                    if let CompoundIdentifier(compound_identifier) = expr {
                        
                        // If the projection comes from the same alias as our table
                        // push it into the remote select.
                        if compound_identifier[0].to_string() == *alias {
                            let select_item = SelectItem::UnnamedExpr(expr.clone());
                            let select_item_string = select_item.to_string();
                            
                            // If select item doesn't already exist in minimum projections add it.
                            if !projection_tracking.contains(&select_item_string) {
                                projection_tracking.push(select_item.to_string());
                                collected.push(select_item);
                            }
                            // If alias doesn't already exist in alias tracking add it.
                            if !alias_tracking.contains(&alias) {
                                alias_tracking.push(alias.clone());
                            }
                        }
                    
                    }
                }
                ControlFlow::<()>::Continue(())
            });

        },
    }
    
    collected
}