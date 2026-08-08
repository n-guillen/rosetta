use sqlparser::ast::{TableFactor, TableWithJoins};
use crate::interpret::modality::Modality;

#[derive(Debug)]
/// An impurity represents an initial table that needs to be purified
/// along with any `JOIN`s to include with it. This serves as the basis
/// to distilling a query by identifying what exactly needs to be purified.
pub struct Impurity {
    /// An initial table for the purification to happen.
    pub initial_table: InitialTable,
    
    /// The indices of `JOIN`s to be included in the purification.
    pub join_indices: Vec<usize>,
}

#[derive(Debug)]
/// The initial table either originates from the `FROM` of a query or a `JOIN`.
pub enum InitialTable {
    /// Originates from the `FROM`.
    From,
    /// Originates from a `JOIN` with the specific indice.
    Join(usize),
}

impl Impurity {
    /// Passes through a select's `FROM` and returns an optional `Impurity`.
    pub fn from_passthrough(from: &TableWithJoins) -> Option<Impurity> {

        // Determine if we include the from relation or not 
        let from_modality = Modality::from_table(&from.relation);
        let include_relation = matches!(from_modality, Modality::Remote);
        
        // Determine if any joins should be included
        let mut join_indices: Vec<usize> = vec![];
        for (i, join) in from.joins.iter().enumerate() {
            
            // Any remote joins are considered impure, and will later
            // be refined by the linking process if they should be
            // included in the remote query or not.
            let join_modality = Modality::from_table(&join.relation);
            if matches!(join_modality, Modality::Remote) { join_indices.push(i); }
        }
        
        // If the include_relation is true, then the initial table belongs to the from's relation.
        let initial_table: Option<InitialTable> = if include_relation {
            Some(InitialTable::From)
            
        // Else include_relation is false and join_indices is populated,
        // meaning the initial table belongs to a join's relation.
        } else if join_indices.len() > 0 {
            // Remove join from join_indices as it will be the main relation.
            let first_index = join_indices.remove(0);
            Some(InitialTable::Join(first_index))
        
        // Otherwise there is no initial table.
        } else { None };

        // Return the impurity if found, or None.
        let Some(initial_table) = initial_table else { return None };
        Some(Impurity {initial_table, join_indices})
    }

    /// Returns a mutable reference to the impurity's initial table with the provided `FROM`.
    //  TO-DO: The join indice is technically unsafe, consider Result<T, E> or Option<T> return type.
    pub fn initial_table_mut_ref<'a>(&self, from: &'a mut TableWithJoins) -> &'a mut TableFactor {
        match self.initial_table {
            InitialTable::From => &mut from.relation,
            InitialTable::Join(i) => &mut from.joins[i].relation,
        }
    }
}