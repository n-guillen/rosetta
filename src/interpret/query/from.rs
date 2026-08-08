/* Use statements */
use sqlparser::ast::TableWithJoins;
use crate::interpret::remote_tables::REMOTE_TABLES;
use crate::interpret::variety::Variety;
use crate::interpret::modality::Modality;

/* Modality implementation
 *
 * The modality of a table is based off whether it is defined in the `REMOTE_TABLES` constant. */
impl Modality {
    
    /// Returns the `Modality` of a table.
    pub fn from_table(table: &sqlparser::ast::TableFactor) -> Modality {
        if let sqlparser::ast::TableFactor::Table { name, .. } = table {
            let true_table_name = name.0.last().unwrap().to_string();
    
            if REMOTE_TABLES.iter().any(|&t| true_table_name.to_lowercase() == t.to_lowercase()) {
                Modality::Remote
            } else {
                Modality::Local
            }
        } else {
            Modality::Unknown
        }
    }
}

/* Variety implementation
 * 
 * A variety can be derived from a selection by the amount 
 * of `FROM`s and/or `JOIN`s in a select statement. */
impl Variety {
    
    /// Returns the `Variety` of a `FROM` indicating if it is a single or multi select.
    pub fn from_selection(from: &Vec<TableWithJoins>) -> Self {
        
        // If the FROM vector is greater than one before checking for JOINs
        // then set multi_select to true.
        if from.len() > 1 {
            Variety::Multiple
        
        // TO-DO: This is technically unsafe, this is assuming there is one FROM
        //        to work with. Consider returning Result<T, E> or Option<T> instead.
        } else {
            // Else if there is only one FROM, check the JOINs to determine
            // if anything is being joined or not.
            if from[0].joins.len() > 0 {
                Variety::Multiple
            } else {
                Variety::Single
            }
        }

    }
}

