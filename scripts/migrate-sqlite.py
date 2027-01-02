"""Copy a stopped SwiftAPI SQLite database to a fresh Hydro database."""
import argparse
import re
import sqlite3
from contextlib import closing
from pathlib import Path


def migrate(source, destination, prefix):
    if not re.fullmatch(r"[A-Za-z][A-Za-z0-9]*_", prefix) or prefix.lower() == "hydro_":
        raise ValueError("supply the previous physical table prefix including the underscore")
    with closing(sqlite3.connect(source.resolve().as_uri() + "?mode=ro", uri=True)) as old:
        destination.touch(exist_ok=False)
        try:
            with closing(sqlite3.connect(destination)) as db:
                old.backup(db)
                db.execute("PRAGMA foreign_keys=ON")
                db.execute("BEGIN IMMEDIATE")
                names = [r[0] for r in db.execute("SELECT name FROM swift_tables")]
                for name in names:
                    if not re.fullmatch(r"[a-z][a-z0-9_]{0,62}", name):
                        raise ValueError("invalid collection name")
                    db.execute(f'ALTER TABLE "{prefix}{name}" RENAME TO "hydro_{name}"')
                if db.execute("SELECT 1 FROM sqlite_schema WHERE name='swift_table_history'").fetchone():
                    db.execute("""UPDATE swift_table_history SET definition =
                        replace(replace(definition, ?, 'CREATE TABLE hydro_'),
                                ?, 'REFERENCES hydro_')""",
                               ("CREATE TABLE " + prefix, "REFERENCES " + prefix))
                if db.execute("PRAGMA foreign_key_check").fetchone():
                    raise ValueError("broken foreign key")
                db.commit()
        except BaseException:
            destination.unlink(missing_ok=True)
            raise


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("destination", type=Path)
    parser.add_argument("prefix")
    args = parser.parse_args()
    migrate(args.source, args.destination, args.prefix)
