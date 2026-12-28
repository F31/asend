use rusqlite::{Connection, TransactionBehavior};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SchemaError {
    Sqlite(String),
    Unsupported { found: u32, expected: u32 },
    MissingTable(&'static str),
}

impl From<rusqlite::Error> for SchemaError {
    fn from(value: rusqlite::Error) -> Self {
        Self::Sqlite(value.to_string())
    }
}

fn read_user_version(conn: &Connection) -> Result<u32, SchemaError> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    Ok(u32::try_from(version).unwrap_or(u32::MAX))
}

fn verify_tables(conn: &Connection, tables: &[&'static str]) -> Result<(), SchemaError> {
    for table in tables {
        let exists: i64 = conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?1",
            [table],
            |row| row.get(0),
        )?;
        if exists == 0 {
            return Err(SchemaError::MissingTable(table));
        }
    }
    Ok(())
}

fn user_object_count(conn: &Connection) -> Result<i64, SchemaError> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE name NOT LIKE 'sqlite_%'",
        [],
        |row| row.get(0),
    )?)
}

pub(crate) struct SchemaMigration {
    pub(crate) from: u32,
    pub(crate) to: u32,
    pub(crate) required_source_tables: &'static [&'static str],
    pub(crate) sql: &'static str,
}

pub(crate) fn initialize_or_migrate(
    conn: &mut Connection,
    expected: u32,
    schema_sql: &str,
    required_tables: &[&'static str],
    migrations: &[SchemaMigration],
) -> Result<(), SchemaError> {
    let found = read_user_version(conn)?;
    if found == expected {
        return verify_tables(conn, required_tables);
    }
    if found == 0 {
        if user_object_count(conn)? != 0 {
            return Err(SchemaError::Unsupported { found: 0, expected });
        }
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;")?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let found_tx = read_user_version(&tx)?;
        if found_tx == expected {
            verify_tables(&tx, required_tables)?;
            tx.commit()?;
            return Ok(());
        }
        if found_tx != 0 || user_object_count(&tx)? != 0 {
            return Err(SchemaError::Unsupported {
                found: found_tx,
                expected,
            });
        }
        tx.execute_batch(schema_sql)?;
        tx.pragma_update(None, "user_version", expected)?;
        verify_tables(&tx, required_tables)?;
        tx.commit()?;
        return Ok(());
    }
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let found_tx = read_user_version(&tx)?;
    if found_tx == expected {
        verify_tables(&tx, required_tables)?;
        tx.commit()?;
        return Ok(());
    }
    let mut current = found_tx;
    while current != expected {
        let Some(migration) = migrations.iter().find(|item| item.from == current) else {
            return Err(SchemaError::Unsupported {
                found: found_tx,
                expected,
            });
        };
        if migration.to <= current || migration.to > expected {
            return Err(SchemaError::Unsupported {
                found: found_tx,
                expected,
            });
        }
        verify_tables(&tx, migration.required_source_tables)?;
        tx.execute_batch(migration.sql)?;
        tx.pragma_update(None, "user_version", migration.to)?;
        current = migration.to;
    }
    verify_tables(&tx, required_tables)?;
    tx.commit()?;
    Ok(())
}

pub(crate) fn verify_existing(
    conn: &Connection,
    expected: u32,
    required_tables: &[&'static str],
) -> Result<(), SchemaError> {
    let found = read_user_version(conn)?;
    if found != expected {
        return Err(SchemaError::Unsupported { found, expected });
    }
    verify_tables(conn, required_tables)
}

pub(crate) fn initialize_fresh(
    conn: &mut Connection,
    expected: u32,
    schema_sql: &str,
    required_tables: &[&'static str],
) -> Result<(), SchemaError> {
    let found = read_user_version(conn)?;
    if found == expected {
        verify_tables(conn, required_tables)?;
        return Ok(());
    }
    if found != 0 {
        return Err(SchemaError::Unsupported { found, expected });
    }
    if user_object_count(conn)? != 0 {
        return Err(SchemaError::Unsupported { found: 0, expected });
    }
    conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;")?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let found_tx = read_user_version(&tx)?;
    if found_tx == expected {
        verify_tables(&tx, required_tables)?;
        tx.commit()?;
        return Ok(());
    }
    if found_tx != 0 || user_object_count(&tx)? != 0 {
        return Err(SchemaError::Unsupported {
            found: found_tx,
            expected,
        });
    }
    tx.execute_batch(schema_sql)?;
    tx.pragma_update(None, "user_version", expected)?;
    verify_tables(&tx, required_tables)?;
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_initialization_rolls_back_on_sql_error() {
        let mut conn = Connection::open_in_memory().unwrap();
        let result = initialize_fresh(
            &mut conn,
            1,
            "CREATE TABLE first_table (id INTEGER);
             CREATE TABLE broken_table (id INTEGER, PRIMARY KEY (missing_column));",
            &["first_table"],
        );
        assert!(matches!(result, Err(SchemaError::Sqlite(_))));
        assert_eq!(read_user_version(&conn).unwrap(), 0);
        assert_eq!(user_object_count(&conn).unwrap(), 0);
    }
}
