<p align="center"><img width="125" alt="Rosetta Logo" src="https://github.com/user-attachments/assets/6bee738b-6ca3-4d08-8b1e-fef19550f1a8" /></p>

# Rosetta Transpiler <a href="https://0rwx.com/#:~:text=ZER0"><img width="20" alt="image" src="https://github.com/user-attachments/assets/c7436e56-70d6-4474-bc27-14e9b59e73f9" /></a>


Rosetta is a T-SQL transpiler for optimizing MSSQL linked server queries to use `OPENQUERY()` following a strict set of rules and recognized notations for local, remote, and hybrid data. This transpiler is dedicated to query safety and maximum performance.

## Foundational Rules
There are a few core rules that are followed among many, specifically how Rosetta determines if a SQL query needs to be optimized or not:
- Locally accessed tables do not need to be optimized.
- Remote accessed tables must use `OPENQUERY()`, not four part names.

## Examples
### Remote tables using `OPENQUERY()`
This input SQL query that is a hybrid of both a local and remote table.

```sql
SELECT * FROM dbo.local AS l
INNER JOIN [cloud].[catalog].dbo.remote AS r ON r.ID = l.ID
```

Is transpiled into the following SQL query.

```sql
SELECT * FROM dbo.local AS l
INNER JOIN OPENQUERY([cloud], 'SELECT * FROM dbo.remote AS r') AS r ON r.ID = l.ID
```

### Projection Optimizations
This input SQL query projects both individual columns and a wildcard.

```sql
SELECT r.ID, r.Active, * FROM dbo.remote AS r
```

Is transpiled into the following SQL query with only the wildcard being used (known as maximum projection).

```sql
SELECT r.ID, r.Active, * FROM OPENQUERY([cloud], 'SELECT * FROM dbo.remote AS r') AS r
```

### Where Optimizations
This input SQL query performs a hybrid `WHERE` clause as it conditions both local and remote columns.

```sql
SELECT * FROM dbo.local AS l
INNER JOIN [cloud].[catalog].dbo.remote AS r ON r.ID = l.ID
WHERE l.ID = 123 AND r.Active = 1
```

Is transpiled into the following SQL query with the `WHERE` clause being split into their respective places.

```sql
SELECT * FROM dbo.local AS l
INNER JOIN OPENQUERY([cloud], 'SELECT * FROM dbo.remote AS r WHERE r.Active = 1') AS r ON r.ID = l.ID
WHERE l.ID = 123
```

### Linking related remote tables
This input SQL query is a hybrid of many remote tables with a local table, all with their own unique aliases.

```sql
SELECT l.ID,
       ra.Active,
       rb.Type
FROM dbo.local AS l
INNER JOIN [cloud].[catalog].dbo.remote_a AS ra ON ra.ID = l.ID
INNER JOIN [cloud].[catalog].dbo.remote_b AS rb ON rb.Type = ra.Type
INNER JOIN [cloud].[catalog].dbo.remote_c AS rc ON rc.Some = rb.Other
WHERE l.ID = 123 AND ra.Active = 1 AND rb.Type = 'Existing' AND rc.CreatedDate > '2003'
```

Is transpiled into the following SQL query with all of the related remote tables being linked into one `OPENQUERY()` with a shared alias (known as alias shadowing).

```sql
SELECT l.ID,
       as__01.Active,
       as__01.Type
FROM dbo.local AS l
INNER JOIN OPENQUERY([cloud], '
  SELECT l.ID,
         ra.Active,
         rb.Type
  FROM dbo.remote_a AS ra
  INNER JOIN dbo.remote_b AS rb ON rb.Type = ra.Type
  INNER JOIN dbo.remote_c AS rc ON rc.Some = rb.Other
  WHERE ra.Active = 1 AND rb.Type = ''Existing'' AND rc.CreatedDate > ''2003''
') AS as__01 ON as__01.ID = l.ID
WHERE l.ID = 123
```

## Limitations
At the moment Rosetta only handles read-only queries on remote tables.
