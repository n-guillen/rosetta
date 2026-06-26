use sqlparser::tokenizer::Span;
use sqlparser::ast::{Expr, FunctionArg, FunctionArgExpr, Ident, ObjectName, ObjectNamePart, Select, TableFactor, TableFunctionArgs, Value, ValueWithSpan};

#[derive(Debug)]
pub struct Pass<'a> {
    pub from_index: usize,
    pub initial_table: &'a mut TableFactor,
    pub join_indices: Vec<usize>,
    pub remote_select:  Select,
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