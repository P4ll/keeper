create table accounts (
    id integer primary key autoincrement,
    name text not null unique,
    archived integer not null default 0 check (archived in (0, 1))
);

create table entries (
    id integer primary key autoincrement,
    account_id integer not null references accounts(id) on delete restrict,
    date text not null,
    is_income integer not null check (is_income in (0, 1)),
    category text not null check (length(category) > 0),
    amount integer not null check (amount > 0)
);

create index entries_account on entries(account_id);

insert into accounts (id, name, archived) values (7, 'Старая карта', 1);
insert into entries (id, account_id, date, is_income, category, amount)
values (19, 7, '2026-02-01', 1, 'Бонус за проект', 7500);
