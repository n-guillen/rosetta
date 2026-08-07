use sqlparser::ast::{Visit, visit_relations};
use std::ops::ControlFlow;

use crate::interpret::remote_tables::REMOTE_TABLES;

#[derive(Debug)]
pub enum Modality {
    Local,
    Remote,
    Hybrid,
    Unknown,
}

impl Modality {

    pub fn from_query<V>(query: &V) -> Modality 
    where
        V: Visit
    {
        let mut all_tables = vec![];
        let _ = visit_relations(query, |table| {
            // Find the table's actual name (excludes multi-identifiers).
            let true_table_name = table.0.last().unwrap();
    
            all_tables.push(format!("{}", true_table_name));
            ControlFlow::<()>::Continue(())
        });
    
        // Determine modality based on remote tables vs. total tables.
        let total_tables_count = all_tables.len();
        let mut remote_tables_found = 0;
    
        for table in all_tables.iter_mut() {
            // Checking if the true table name is exactly the same as our remote tables
            if REMOTE_TABLES.iter().any(|&t| table.to_lowercase() == t.to_lowercase()) {
                remote_tables_found += 1;
            }
        }
    
        if remote_tables_found == total_tables_count {
            Modality::Remote
        } else if remote_tables_found < total_tables_count && remote_tables_found > 0 {
            Modality::Hybrid
        } else if remote_tables_found == 0 {
            Modality::Local
        } else {
            Modality::Unknown
        }
    }
    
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
