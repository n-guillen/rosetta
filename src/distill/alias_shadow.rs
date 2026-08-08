use std::ops::ControlFlow;

use sqlparser::ast::Expr::{BinaryOp, CompoundIdentifier};
use sqlparser::ast::{Join, TableFactor, TableWithJoins, VisitMut, visit_expressions, visit_expressions_mut};
use sqlparser::ast::JoinOperator::{*};
use sqlparser::ast::JoinConstraint::On;

/// An alias shadow contains a shared index for a group of alises to be shadowed under.
pub struct AliasShadow {
    /// The shared index.
    pub index: String,
    
    /// The `Vec` of string aliases to shadow under the one index.
    pub aliases: Vec<String>,
}

impl AliasShadow {
    /// Easily create an alias shadow from a `usize` type index.
    pub fn from_index(index: usize, aliases: Vec<String>) -> AliasShadow {
        let index = String::from("as__".to_owned() + &index.to_string());
        AliasShadow { index, aliases }
    }

    /// Easily apply the alias shadow to any type that implements the `VisitMut` trait.
    // TODO: Return a Result<T, E>.
    // TODO: Exclude subqueries aliases from being shadowed.
    pub fn apply_to<V>(&self, query: &mut V)
    where
        V: VisitMut
    {
        let _ = visit_expressions_mut(query, |expr| {

            // (only handling compound identifiers...)
            if let CompoundIdentifier(compound_identifier) = expr {
                if *&self.aliases.contains(&compound_identifier[0].value) {
                    compound_identifier[0].value = self.index.clone();
                }
            }
            ControlFlow::<()>::Continue(())
        });
    }
}