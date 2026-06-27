use sqlparser::tokenizer::Span;
use sqlparser::ast::{Expr, FunctionArg, FunctionArgExpr, Ident, ObjectName, ObjectNamePart, TableFactor, TableFunctionArgs, TableWithJoins, Value, ValueWithSpan};

use crate::interpret::modality::Modality;

#[derive(Debug)]
/// An impurity represents an initial table that needs to be purified
/// along with any `JOIN`s to include with it. This serves as the basis
/// to distilling a query by identifying what exactly needs to be purified.
pub struct Impurity<'a> {
    /// An initial table for the purification to happen.
    ///
    /// **Note:** This is a mutable reference `&mut` to the table
    /// that will be purified, keep in mind the lifetime.
    pub initial_table: &'a mut TableFactor,
    
    /// The indices of `JOIN`s to be included in the purification.
    pub join_indices: Vec<usize>,
}

impl<'a> Impurity<'a> {
    /// Passes through a select's `FROM` and returns an optional `Impurity`.
    /// This function contains the linking process.
    pub fn from_passthrough(from: &mut TableWithJoins) -> Option<Impurity> {

        // Determine if we include the from relation or not 
        let from_modality = Modality::from_table(&from.relation);
        let include_relation = matches!(from_modality, Modality::Remote);
        
        // Determine if any joins should be included
        let mut join_indices: Vec<usize> = vec![];
        for (i, join) in from.joins.iter().enumerate() {
            
            // This is the linking process, at the moment it isn't very robust.
            // (any remote table can make it through...)
            let join_modality = Modality::from_table(&join.relation);
            if matches!(join_modality, Modality::Remote) { join_indices.push(i); }
        }
        
        // Create a mutable reference to the initial table.
        let initial_table: Option<&mut TableFactor> = if include_relation {
            Some(&mut from.relation)
        } else if join_indices.len() > 0 {
            let first_index = join_indices.remove(0);
            Some(&mut from.joins[first_index].relation)
        } else {
            None
        };
        
        // Return the impurity if found, or None.
        if let Some(initial_table) = initial_table {
            Some(Impurity {initial_table, join_indices})
        } else {
            None
        }
    }
}

pub fn to_openquery(name: &mut ObjectName, args: &mut Option<TableFunctionArgs>, remote_query: String) -> Result<(), Box<dyn std::error::Error>> {
    // Changing the table into OPENQUERY
    let oq_ident = Ident {
        value: String::from("OPENQUERY"),
        quote_style: None,
        span: Span::empty()
    };
    let oq_objectnamepart = ObjectNamePart::Identifier(oq_ident);
    let oq_objectname = ObjectName (vec![oq_objectnamepart]);
    *name = oq_objectname;

    // Creating the "[ELEMENTS-READ-ONLY]" and populating the remote query
    let oq_valuewithspan_servername = ValueWithSpan {
        value: Value::Number(String::from("[ELEMENTS-READ-ONLY]"), false),
        span: Span::empty(),
    };
    let oq_expr_servername = Expr::Value(oq_valuewithspan_servername);
    let oq_functionargexpr_servername = FunctionArgExpr::Expr(oq_expr_servername);
    let oq_functionarg_servername = FunctionArg::Unnamed(oq_functionargexpr_servername);

    let oq_valuewithspan_query = ValueWithSpan {
        value: Value::SingleQuotedString(remote_query), // The remote query!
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

    Ok(())
}