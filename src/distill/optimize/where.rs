use sqlparser::ast::{BinaryOperator, Expr, Join};
use crate::interpret::operation_node::{OperationNode, Side, Split};

impl OperationNode {

    pub fn optimize(&mut self) -> Result<(Option<Expr>, Option<Expr>), ()> {

        // TO-DO: Return specific type error for this case (root's valid is unknown).
        let Some(root_valid) = self.is_valid() else { return Err(()); };

        if root_valid {
            // Collect any invalid nodes while splitting.
            // (ignoring the result in favor of the vec's length).
            let mut invalid_nodes = vec![];
            let _ = self.split(&mut invalid_nodes);
            
            // Create the local where clause depending on the count of split nodes.
            let local_where = match invalid_nodes.len() {
                0 => None,
                1 => invalid_nodes[0].to_expr(),
                
                // If there are more than 1 then all of them must be grouped into a binary tree.
                // The grouped binary tree will exclusively be the "AND" operator.
                _ => {
                    let mut combined = invalid_nodes.remove(0);
                    for node in invalid_nodes {
                        combined = OperationNode::GroupNode { op: BinaryOperator::And, left: Box::new(combined), right: Box::new(node), valid: Some(false), split: None, nested: true }
                    }
                    combined.to_expr()
                },
            };
            
            Ok((self.to_expr(), local_where))
        
        // TO-DO: Return specific type error for this case (invalid root).
        } else { return Err(()); }
    }

    pub fn split(&mut self, collection: &mut Vec<OperationNode>) -> Result<(), ()> {
        
        // Only perform splitting on group nodes, otherwise return error.
        // TO-DO: Return specific error type for this case (cannot split on non-group node).
        let OperationNode::GroupNode {left, right, split, ..} = self else {
            return Err(());
        };
        
        // Recursively split on the left and right children.
        // (ignoring the result as we don't want to stop recursion).
        let _ =  left.split(collection);
        let _ = right.split(collection);
        
        // Perform the split if there is some valid side.
        if let Some(Split::Side(side)) = split {            
            
            // Determine the valid or invalid node based on the valid side.
            let (valid_node, invalid_node) = match side {
                Side::Left  => ( *left.clone(), *right.clone()),
                Side::Right => (*right.clone(),  *left.clone()),
            };

            // Collect the invalid side and mutate the self to be the valid side.
            collection.push(invalid_node);
            *self = valid_node;
            
            Ok(())
        
        // TO-DO: Return specific error type for this case (cannot split on non-side split variant).
        } else { Err(()) }
    
    }
    
}


pub fn optimize_where(selection: &Option<Expr>, collected_aliases: &Vec<String>, _joins: &mut Vec<Join>) -> Option<(Option<Expr>, Option<Expr>)> {
    // Create an operation node tree from the where clause.
    let where_clause = selection.as_ref()?;
    let mut root = OperationNode::from_expression(where_clause)?;
    
    // Validate the entire tree and optimize the remote and local where clause from it.
    // TO-DO: Handle optimizing with join conditions.
    root.validate(collected_aliases).ok()?;
    let (remote_where, local_where) = root.optimize().ok()?;

    // Return the remote and local where clauses after optimized.
    Some((remote_where, local_where))
}