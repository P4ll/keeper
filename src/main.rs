mod app;
mod database;
mod ledger;
mod ui;

use anyhow::{Context, Result};
use std::{fs::DirBuilder, os::unix::fs::DirBuilderExt, path::PathBuf};

fn main() -> Result<()> {
    let home = std::env::var_os("HOME").context("Не задана домашняя папка (HOME).")?;
    let dir = PathBuf::from(home).join("Library/Application Support/Keeper");
    DirBuilder::new().recursive(true).mode(0o700).create(&dir)?;
    ui::run(dir)
}
