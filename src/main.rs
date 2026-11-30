mod app;
mod ledger;

use ledger::Ledger;
use std::{fs::DirBuilder, os::unix::fs::DirBuilderExt, path::PathBuf};

fn main() -> ledger::Result<()> {
    let home = std::env::var_os("HOME").ok_or("Не задана домашняя папка (HOME).")?;
    let dir = PathBuf::from(home).join("Library/Application Support/Keeper");
    DirBuilder::new().recursive(true).mode(0o700).create(&dir)?;
    app::run(Ledger::open(&dir.join("keeper.sqlite3"))?)
}
