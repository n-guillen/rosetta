# Rosetta Transpiler
Rosetta is a T-SQL transpiler for optimizing MSSQL linked server queries to use `OPENQUERY()` following a strict set of rules and recognized notations for local, remote, and hybrid data. This transpiler is dedicated to query safety and maximum performance.

## Foundational Rules
There are a few core rules that are followed among many, specifically how Rosetta determines if a SQL query needs to be optimized or not:
- Locally accessed tables do not need to be optimized.
- Remote accessed tables must use `OPENQUERY()`, not four part names.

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
At the moment Rosetta only handles read-only queries on remote tables.
