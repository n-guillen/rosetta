use sqlparser::ast::Select;
use sqlparser::ast::GroupByExpr::Expressions;
use sqlparser::ast::SelectFlavor::Standard;
use sqlparser::ast::helpers::attached_token::AttachedToken;
use sqlparser::tokenizer::{Span, Token, TokenWithSpan, Word};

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