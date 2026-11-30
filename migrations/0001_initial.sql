-- Keeper 0.1.0 shipped this schema without a version marker.
create table if not exists accounts (
    id integer primary key autoincrement,
    name text not null unique,
    archived integer not null default 0 check (archived in (0, 1))
);

create table if not exists entries (
    id integer primary key autoincrement,
    account_id integer not null references accounts(id) on delete restrict,
    date text not null,
    is_income integer not null check (is_income in (0, 1)),
    category text not null check (length(category) > 0),
    amount integer not null check (amount > 0)
);

create index if not exists entries_account on entries(account_id);
