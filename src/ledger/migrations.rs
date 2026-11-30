use anyhow::{Context, Result, bail};
use rusqlite::{Connection, TransactionBehavior};

pub(super) const ALL: &[&str] = &[
    include_str!("../../migrations/0001_initial.sql"),
    include_str!("../../migrations/0002_account_currency.sql"),
    include_str!("../../migrations/0003_entry_time.sql"),
    include_str!("../../migrations/0004_account_opening_balance.sql"),
    include_str!("../../migrations/0005_categories.sql"),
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
        bail!(
            "Неподдерживаемая версия схемы базы: {version}. Эта версия Keeper поддерживает схемы от 0 до {latest}."
        );
    }

    for (index, sql) in migrations.iter().enumerate().skip(version as usize) {
        tx.execute_batch(sql)
            .with_context(|| format!("Не удалось применить миграцию {}", index + 1))?;
    }
    if version != latest {
        tx.pragma_update(None, "user_version", latest)?;
    }
    let result = validate(&tx)?;
    tx.commit()?;
    Ok(result)
}
