# Upgrading to Hydrogen

Work on a backup. Rename source files to end in `.hydro` and update each
`Use` path, project entry point, build command and editor association.
Keep relative paths and UTF-8 contents intact. The default entry point is
`main.hydro`. Run `hydro check main.hydro` before executing a migrated project.

Install the toolchain in a fresh directory. The compiler is `hydro`, the
server is `hydro-lsp`, and environment variables use `HYDRO_`. Update
deployment settings including database connections and secrets. Install
the new VSIX, disable the previous extension, migrate settings to `hydro.*`
and restart VS Code. Diagnostics now use H followed by the same four digits.

Cargo packages are `hydro-toolchain` and `hydro-runtime`. Rust crate names
are `hydro` and `hydro_runtime`. Rebuild dependencies and native programs.
ABI 4 exports use `hydro_` and Windows uses `hydro_entry`. Deploy the
matching hydro_runtime.dll or libhydro_runtime.so. Keep old binaries and
their original runtime together for rollback.

## Named SwiftAPI tables

Stop writers and back up the database before switching. Only named relational
tables change. Document collections and logical collection names are unchanged.
Find the old physical prefix by comparing a table name to its collection name.
For SQLite run `python3 scripts/migrate-sqlite.py original.db migrated.db OLD_PREFIX`
with that prefix including its trailing underscore. Use SQLite 3.37 or newer.
The destination must be new. Check the copied records before changing paths.

On a PostgreSQL backup, run the following through psql with the previous
physical prefix supplied as the variable `old_prefix`. Check that each new
physical name fits 63 bytes (57 bytes for the logical name). Rename longer
collections separately before upgrading. Review the resulting tables before
switching connections.

```sql
\set ON_ERROR_STOP on
BEGIN;
SELECT format('ALTER TABLE %I RENAME TO %I', :'old_prefix' || name, 'hydro_' || name)
FROM swift_relations
\gexec
COMMIT;
```

---

[Hydrogen language guide](../spec/accepted/language.md) · [Build instructions](BUILDING.md)
