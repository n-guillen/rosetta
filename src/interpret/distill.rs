use sqlparser::ast::Expr;
use sqlparser::ast::GroupByExpr::Expressions;
use sqlparser::ast::Select;
use sqlparser::ast::SelectFlavor::Standard;
use sqlparser::ast::TableFunctionArgs;
use sqlparser::ast::helpers::attached_token::AttachedToken;
use sqlparser::tokenizer::Span;
use sqlparser::tokenizer::Token;
use sqlparser::tokenizer::TokenWithSpan;
use sqlparser::tokenizer::Word;
use sqlparser::ast::{FunctionArg, FunctionArgExpr, Ident, ObjectName, ObjectNamePart};
use sqlparser::ast::{Value, ValueWithSpan};

pub fn empty_select() -> Select {
    sqlparser::ast::Select {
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
        projection: vec![],
        exclude: None,
        into: None,
        from: vec![],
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
    }
}

pub fn purify_table(name: &mut ObjectName, args: &mut Option<TableFunctionArgs>, remote_query: String) -> Result<(), Box<dyn std::error::Error>> {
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