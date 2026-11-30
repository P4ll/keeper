use super::model::Result;
use rusqlite::{Connection, TransactionBehavior};

pub(super) const ALL: &[&str] = &[
    include_str!("../../migrations/0001_initial.sql"),
    include_str!("../../migrations/0002_account_currency.sql"),
    include_str!("../../migrations/0003_entry_time.sql"),
    include_str!("../../migrations/0004_account_opening_balance.sql"),
];

pub(super) fn apply<T>(
    db: &mut Connection,
    migrations: &[&str],
    validate: impl FnOnce(&Connection) -> Result<T>,
) -> Result<T> {
    // Lock before reading the version so two processes cannot apply the same migration.
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let version: i64 = tx.pragma_query_value(None, "user_version", |row| row.get(0))?;
    let latest = migrations.len() as i64;
    if !(0..=latest).contains(&version) {
        return Err(format!(
            "Неподдерживаемая версия схемы базы: {version}. Эта версия Keeper поддерживает схемы от 0 до {latest}."
        )
        .into());
    }

    for (index, sql) in migrations.iter().enumerate().skip(version as usize) {
        tx.execute_batch(sql)
            .map_err(|error| format!("Не удалось применить миграцию {}: {error}", index + 1))?;
    }
    if version != latest {
        tx.pragma_update(None, "user_version", latest)?;
    }
    let result = validate(&tx)?;
    tx.commit()?;
    Ok(result)
}
