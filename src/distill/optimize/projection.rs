use std::{ops::ControlFlow, vec};
use sqlparser::{ast::{Expr::{self, CompoundIdentifier, Identifier}, Ident, OrderBy, SelectItem::{self, QualifiedWildcard, Wildcard}, SelectItemQualifiedWildcardKind::{self, ObjectName}, TableWithJoins, Visit, visit_expressions}, tokenizer::Span};
use crate::interpret::variety::Variety;

/// Projection optimization returns a result of a successful optimization, or error. A successful 
/// optimization includes the most optimal projections in a `Vec` along with the projection variety.
/// 
/// The most optimial projection choice is decided based off of the selection and projection variety
/// along with whether the original query was using wildcards or not. Safety rules ensure that projection
/// collision is avoided by rejecting optimizations on multi-select & multi-project varieties.
pub fn optimize_projection(select_variety: &Variety<Option<String>, String>, projections: &Vec<SelectItem>, selection: &TableWithJoins, where_clause: &Option<Expr>, order_by: &Option<OrderBy>) -> Result<(Vec<SelectItem>, Variety<Option<String>, String>), ()> {
    
    // Projections and aliases are tracked using a vec of strings.
    let mut minimum_projections: Vec<SelectItem> = vec![];
    let mut projection_tracking: Vec<String> = vec![];
    let mut alias_tracking: Vec<String> = vec![];

    // The various different components of the original query are explicitly collected
    // and pushed directly into the minimum_projections.
    minimum_projections.extend(collect_projections(projections,  select_variety, &mut projection_tracking, &mut alias_tracking));
    minimum_projections.extend(collect_projections(selection,    select_variety, &mut projection_tracking, &mut alias_tracking));
    minimum_projections.extend(collect_projections(where_clause, select_variety, &mut projection_tracking, &mut alias_tracking));
    minimum_projections.extend(collect_projections(order_by,     select_variety, &mut projection_tracking, &mut alias_tracking));
    
    // An optional wildcard projection is created from the original query's projections to help determine the projection variety.
    // The projection variety is determined based off of the select_variety and if a wildcard was used or not.
    let wildcard_projection = WildcardProjection::from_projections(projections, select_variety, &mut alias_tracking);
    let projection_variety = match &wildcard_projection {
        // If an un-aliased wildcard is being projected.
        Some(WildcardProjection::Wildcard) => {

            // If the select_variety is singular then so is the project variety,
            // but if it is multiple then this is unsafe and must return an error.
            match &select_variety {
                Variety::Single(alias) => Variety::Single(alias.clone()),
                
                // TO-DO: Return specific error type for this case (projection collision).
                Variety::Multiple(_) => return Err(()),
            }      
        },

        // If aliased wildcards are being projected.
        Some(WildcardProjection::QualifiedWildcard(qualified_aliases)) => {

            // If there is more than one qualified wildcard or tracked alias return error.
            // TO-DO: Return specific error type for this case (projection collision).
            if (qualified_aliases.len() | alias_tracking.len()) > 1 { return Err(()) }
            
            // TO-DO: Return specific error type for propagations (missing qualified aliases or alias tracking).
            if qualified_aliases.first().ok_or(())? == alias_tracking.first().ok_or(())? {
                Variety::Single(Some(qualified_aliases[0].clone()))

            // TO-DO: Return specific error type for this case (mismatching qualified alias on single-project).
            } else { return Err(()) }
        },

        // If no wildcards are being projected then projection variety
        // is solely based off the uniquely tracked aliases.
        None => {
            match alias_tracking.len() {
                // No aliases indicate the projection is single due to no alias to collect projections for. // TO-DO: Consider making this safer? This seems lazy to only determine based off the tracked aliases, consider also the select_variety.
                0 => Variety::Single(None),

                // A single alias indicates that truly only one table is being projected from.
                1 => Variety::Single(Some(alias_tracking[0].clone())),
                
                // Otherwise any other number is considered multiple projections.
                _ => Variety::Multiple(alias_tracking),
            }
        },
    };
    
    // Choose to either return the minimum or maximum projection (along with projection variety)
    // based on whether a wildcard was used or not.
    if let Some(wildcard) = wildcard_projection {
        
        // Turn the wildcard into an actual projection and return it.
        let maximum_projections = vec![wildcard.to_projection()?];
        Ok((maximum_projections, projection_variety))
    } else {
        
        // Returning minimum projection since no wildcards were used.
        Ok((minimum_projections, projection_variety))
    }
}

#[derive(Debug)]
/// The wildcard projection represents which kind of wildcard is being projected.
/// The `Wildcard` variant indicates a wildcard for all tables, and the `QualifiedWildcard`
/// indicates a `Vec<String>` of wildcards used with aliases (ex. `alias.*`).
pub enum WildcardProjection {
    /// A wildcard for all tables.
    Wildcard,
    /// A `Vec<String>` of aliases that are projected with a wildcard.
    QualifiedWildcard(Vec<String>),
}

impl WildcardProjection {
    /// Iterates through a reference of projections (`&Vec<SelectItem>`) and returns an optional `WildcardProjection`.
    /// Any non-aliased wildcard will immediately return as the `Wildcard` variant, while aliased wildcards will be
    /// uniquely returned inside of the `QualifiedWildcard` variant (only if the aliases align with the select variety).
    pub fn from_projections(projections: &Vec<SelectItem>, select_variety: &Variety<Option<String>, String>, alias_tracking: &mut Vec<String>) -> Option<Self> {
        let mut qualified_wildcards = vec![];
        let mut qualified_tracking = vec![];
    
        // Iterate through the reference of projections.
        for column in projections {
            match column {
                // Return immediately as an un-aliased wildcard if matched.
                Wildcard(_) => return Some(WildcardProjection::Wildcard),
    
                // Otherwise collect any qualified wildcards on aliases in the select_variety.
                QualifiedWildcard(ObjectName(object_name), ..) => {
                    let qualified_alias = object_name.0[0].to_string();
    
                    // Determine if the qualified wildcard should be collected or not.
                    let collect = match &select_variety {
                        // If the select_variety is singular (with an alias) that is equal
                        // to the qualified alias then collect.
                        Variety::Single(Some(alias)) => qualified_alias == *alias,
                        
                        // If the select_variety is multiple then check if the qualified
                        // aliases is contained in the multiple aliases.
                        Variety::Multiple(collected_aliases) => collected_aliases.contains(&qualified_alias),
                        
                        // Otherwise don't collect.
                        _ => false,
                    };
                    if collect {
                        // If qualified alias doesn't already exist in alias tracking add it.
                        if !alias_tracking.contains(&qualified_alias) {
                            alias_tracking.push(qualified_alias.clone());
                        } 
                        
                        // If the qualified alias doesn't already exist in tracking, push it.
                        if !qualified_tracking.contains(&qualified_alias.to_string()) {
                            qualified_tracking.push(qualified_alias.to_string());
                            qualified_wildcards.push(qualified_alias);
                        }
                    }

                },
                _ => {},
            }
        }
        
        // Return an option for the qualified wildcard, as an un-aliased wildcard would've
        // already been returned if matched earlier.
        if qualified_wildcards.is_empty() {
            None
        } else {
            Some(WildcardProjection::QualifiedWildcard(qualified_wildcards))
        }
    }
    
    /// Returns the wildcard projection as an actual `SelectItem` projection.
    //  TO-DO: Return specific error type for error variant (cannot return projection from empty qualified aliases).
    pub fn to_projection(&self) -> Result<SelectItem, ()> {
        match self {
            // Simply return a wildcard.
            WildcardProjection::Wildcard => Ok(SelectItem::Wildcard(sqlparser::ast::WildcardAdditionalOptions { wildcard_token: sqlparser::ast::helpers::attached_token::AttachedToken(sqlparser::tokenizer::TokenWithSpan { token: sqlparser::tokenizer::Token::Ampersand, span: sqlparser::tokenizer::Span::empty() }), opt_ilike: None, opt_exclude: None, opt_except: None, opt_replace: None, opt_rename: None, opt_alias: None })),

            // Return the first qualified alias if any, otherwise return an error.
            WildcardProjection::QualifiedWildcard(qualified_aliases) => Ok(SelectItem::QualifiedWildcard(SelectItemQualifiedWildcardKind::Expr(Expr::Identifier(Ident{value: qualified_aliases.first().ok_or(())?.clone(), quote_style: None, span: Span::empty()})), sqlparser::ast::WildcardAdditionalOptions { wildcard_token: sqlparser::ast::helpers::attached_token::AttachedToken(sqlparser::tokenizer::TokenWithSpan { token: sqlparser::tokenizer::Token::Ampersand, span: sqlparser::tokenizer::Span::empty() }), opt_ilike: None, opt_exclude: None, opt_except: None, opt_replace: None, opt_rename: None, opt_alias: None })),
        }
    }
}


/// Collects a unique `Vec` of projections based on the select variety's variants
/// while also keeping track of the unique aliases being projected in the collection.
/// 
/// Projections can be collected on any generic type `V` which implement the `Visit` trait.
pub fn collect_projections<V>(query: &V, select_variety: &Variety<Option<String>, String>, projection_tracking: &mut Vec<String>, alias_tracking: &mut Vec<String>) -> Vec<SelectItem> 
where V: Visit {
    let mut collected: Vec<SelectItem> = vec![];
    
    // Depending on the select_variety handle collecting the projections differently.
    #[allow(unused_must_use)]
    let _ = match select_variety {
        // For a singular non-alias variety collect any projections.
        Variety::Single(None) => visit_expressions(query, |expr| {
        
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
        }),
        
        // For a singular aliased varient collect any projection with a matching alias.
        Variety::Single(Some(alias)) => visit_expressions(query, |expr| {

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
        }),

        // For a multiple variant collect any projections with an alias contained in the destructured collected aliases.
        Variety::Multiple(collected_aliases) => visit_expressions(query, |expr| {
            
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
        }),
    };
    
    collected
}