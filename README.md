# Rosetta Interpreter
The Rosetta interpreter is a binary (local/remote) connection interpreter for MSSQL server queries utilizing `OPENQUERY()`. The interpreter follows a set of rules and recognized notations to transpile remote and hybrid queries into a valid SQL query.

## Foundational Rules
The interpreter has a few core rules it follows among many, specifically how it determines if a SQL query is valid or not:
- Local tables are valid.
- Remote tables are only valid if used in an `OPENQUERY()` function.

## Example
The original SQL query that is a hybrid of both a local and remote table.

```sql
SELECT * FROM dbo.local AS l
INNER JOIN [cloud].[catalog].dbo.remote AS r ON r.ID = l.ID
```

Is transpiled into the following valid SQL query.

```sql
SELECT * FROM dbo.local AS l
INNER JOIN OPENQUERY([cloud], 'SELECT * FROM dbo.remote AS r') AS r ON r.ID = l.ID
```

## Limitations
At the moment the interpreter only handles read-only queries to the remote tables.
