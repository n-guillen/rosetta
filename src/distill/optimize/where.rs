use sqlparser::ast::Expr::{BinaryOp, CompoundIdentifier, Nested, Value};
use sqlparser::ast::{BinaryOperator, Expr, Join};
use sqlparser::ast::BinaryOperator::{Gt, Lt, GtEq, LtEq, Eq, NotEq, And, Or};
use crate::interpret::variety::Variety;

#[derive(Debug)]
pub enum OperationType {
    TrueOperation(Expr),
    GroupOperation{left: Expr, op: BinaryOperator, right: Expr},
}

impl OperationType {
    pub fn from_expression(expression: &Expr) -> Option<OperationType> {

        // The most common expression will be a BinaryOp variant.
        let mut operation: Option<OperationType> = None;
        if let BinaryOp {left, op, right} = expression {

            // Determine if the operator is true or group variant
            // based off of the various different operators.
            operation = match op {
                Eq | NotEq | Gt | Lt | GtEq | LtEq => { 
                    Some(OperationType::TrueOperation(expression.clone()))
                },
                op@ (And | Or) => {
                    Some(OperationType::GroupOperation{left: *left.clone(), op: op.clone(), right: *right.clone()})
                },
                _ => { None }
            }
        } // TO-DO: Add true expression for InList...

        return operation;
    }
}

#[derive(Debug, Clone)]
pub enum OperationNode {
    TrueNode {
        expression: Expr,
        valid: Option<bool>,
        nested: bool,
    },
    GroupNode {
        op: BinaryOperator,
        left: Box<OperationNode>,
        right: Box<OperationNode>,
        valid: Option<bool>,
        split: Option<Split>,
        nested: bool,
    }
}

#[derive(Debug, Clone)]
pub enum Split {
    Side(Side),
    Related,
}

#[derive(Debug, Clone)]
pub enum Side {
    Left,
    Right,
}

impl OperationNode {
    pub fn from_expression(mut expression: &Expr) -> Option<OperationNode> {
        // Determine if the expression is nested, if so then re-bind expression parameter.
        let mut nested = false;
        if let Nested(nested_expression) = expression { nested = true; expression = nested_expression; }
        let valid = None; // (valid is unknown at this point).

        // Find the operation type if some, otherwise return from function as none.
        let operation_type = OperationType::from_expression(&expression)?;
        match operation_type {
            // If the expression is a true operation then return it as a node.
            OperationType::TrueOperation(expression) => Some(OperationNode::TrueNode { expression, valid, nested}),

            // Otherwise the expression is a grouping operation, so recursively
            // collect children until the end of the operation tree.
            OperationType::GroupOperation { left, op, right } => {

                // Default returning group node's split as None (as it is unknown at this point).
                let split: Option<Split> = None;
        
                // Create the left and right nodes recursively and return them as stored on the heap.
                let left_node  = OperationNode::from_expression(&left)?;
                let right_node = OperationNode::from_expression(&right)?;
                Some(OperationNode::GroupNode { op, left: Box::new(left_node), right: Box::new(right_node), valid, split, nested})
            },
        }

    }

    pub fn validate(&mut self, select_variety: &Variety<Option<String>, String>) -> Result<bool, ()> {
        
        match self {
            // Determine if the operation is a valid optimization uniquely for True and Group variants.
            // True variants are validated based on a relevant table operation with a hardcoded value.
            OperationNode::TrueNode { expression, valid, ..} => {
                
                // The BinaryOp is the most common true expression to validate.
                if let BinaryOp { left, right, .. } = expression {
                    
                    // If this is a true operation (a non-grouping op) then determine
                    // if a compound identifier's alias is contained in the provided
                    // collected_aliases, meaning it is a potential optimization.
                    *valid = match (&**left, &**right) {
                        
                        // Checking if the compound identifier is being operated
                        // against a hardcoded value (ignored) and if the alias
                        // is contained in our collected aliases.

                        // TO-DO: Handle single identifiers, only compound identifiers will be optimized (not efficient).
                        (CompoundIdentifier(c), Value(..)) |
                        (Value(..), CompoundIdentifier(c)) => {
                            
                            // Determine if the compound identifier matches the alias of the table(s).
                            let identifer = &c[0].to_string();
                            match select_variety {
                                Variety::Single(Some(alias)) => {
                                    Some(identifer == alias)
                                },
                                Variety::Multiple(collected_aliases) => {
                                    Some(collected_aliases.contains(&c[0].to_string()))
                                },
                                _ => Some(false),
                            }

                        },
                        _ => {Some(false)},
                    };
                    
                // TO-DO: Return specific error type for this case (unknown true operation expression).
                } else { return Err(()); }

            },
            
            // Group variants are validated against the validation of their left and right child based on the grouping operator.
            OperationNode::GroupNode { left, op, right, valid, split, ..} => {
                
                // Recursively validate the children until the end of the operation tree.
                let  left_valid =  left.validate(select_variety)?;
                let right_valid = right.validate(select_variety)?;

                // Set the group node's split to related if either children are of split.
                if left.is_split() || right.is_split() { *split = Some(Split::Related); }
        
                // Handle specific operators unqiquely, as they have different validation rules.
                // An AND operator can be split if only one side is valid.
                if let BinaryOperator::And = op {
                    *valid = match (left_valid, right_valid) {
                        
                        // If either children are both valid or not, then return that.
                        (true, true)   => Some(true),
                        (false, false) => Some(false),

                        // Or if either one child is invalid, return valid along with
                        // mutating split for the side that is valid (binding tuple to children).
                        children@ (true, false) |
                        children@ (false, true) => {
                            let valid_side = if children.0 { Side::Left } else { Side::Right };
                            *split = Some(Split::Side(valid_side));

                            Some(true)
                        },
                    }
        
                // An OR operator can only be valid if both sides are, anything else is invalid.
                } else if let BinaryOperator::Or = op {
                    *valid = match (left_valid, right_valid) {
                        
                        // If both children are valid, then return valid as long as
                        // this node's split is of None (meaning it isn't related to a split).
                        // Splitting further down the tree is considered poisonous for an OR.
                        (true, true) => Some(split.is_none()),
                        
                        // Any other possibility is invalid because it would be poisonous.
                        _ => Some(false),
                    }
        
                // TO-DO: Return specific type error for this case (unknown group operator).
                } else { return Err(()); }
            },
        }

        // Finally return whether node is valid or not.
        // TO-DO: Return specific error type for this case (unknown validation error).
        if let Some(valid) = self.is_valid() { Ok(valid) } else { Err(()) }
    }
    
    pub fn is_valid(&self) -> Option<bool> {
        match self {
            OperationNode::TrueNode  {valid, ..} => valid.clone(),
            OperationNode::GroupNode {valid, ..} => valid.clone(),
        }
    }

    pub fn is_split(&self) -> bool {
        let OperationNode::GroupNode {split, ..} = self else { return false };
        if split.is_some() { true } else { false }
    }
    
    pub fn to_expr(&self) -> Option<Expr> {
        match self {
            
            // A true node's expression is cloned and nested if necessary.
            OperationNode::TrueNode { expression, nested, .. } => {
                
                // The expression is wrapped in a nested expression if indicated.
                let expr = if *nested { Nested(Box::new(expression.clone())) } else { expression.clone() };
                Some(expr)
            },
            
            // A group node is turned into an expression by the operator with recursively turning the children into expressions.
            OperationNode::GroupNode { op, left, right, nested, .. } => {
                
                // Turn the children into expressions using recursion.
                let  left_expression =  left.to_expr()?;
                let right_expression = right.to_expr()?;

                // Construct the expression with the left and right childern already recursed, nest if indicated.
                let mut expression = BinaryOp { left: Box::new(left_expression), op: op.clone(), right: Box::new(right_expression) };
                if *nested { expression = Nested(Box::new(expression)); }

                Some(expression)
            },
        }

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
}


pub fn optimize_where(selection: &Option<Expr>, select_variety: &Variety<Option<String>, String>, _joins: &mut Vec<Join>) -> Option<(Option<Expr>, Option<Expr>)> {
    // Create an operation node tree from the where clause.
    let where_clause = selection.as_ref()?;
    let mut root = OperationNode::from_expression(where_clause)?;
    
    // Validate the entire tree and optimize the remote and local where clause from it.
    // TO-DO: Handle optimizing with join conditions.
    root.validate(select_variety).ok()?;
    let (remote_where, local_where) = root.optimize().ok()?;

    // Return the remote and local where clauses after optimized.
    Some((remote_where, local_where))
}