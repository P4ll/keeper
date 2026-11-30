create table categories (
    id integer primary key,
    is_income integer not null check (is_income in (0, 1)),
    name text not null check (length(name) > 0),
    unique (is_income, name)
);

insert into categories (is_income, name) values
    (1, 'Зарплата'),
    (1, 'Подработка'),
    (1, 'Подарки'),
    (1, 'Другое'),
    (0, 'Продукты'),
    (0, 'Кафе'),
    (0, 'Рестораны'),
    (0, 'Кальянные'),
    (0, 'Табачка'),
    (0, 'Транспорт'),
    (0, 'Жильё'),
    (0, 'Здоровье'),
    (0, 'Покупки'),
    (0, 'Досуг'),
    (0, 'Другое');

insert into categories (is_income, name)
select distinct is_income, category from entries where true
on conflict (is_income, name) do nothing;

create table entries_with_categories (
    id integer primary key autoincrement,
    account_id integer not null references accounts(id) on delete restrict,
    date text not null,
    category_id integer not null references categories(id) on delete restrict,
    amount integer not null check (amount > 0),
    time text check (time glob '[01][0-9]:[0-5][0-9]' or time glob '2[0-3]:[0-5][0-9]')
);

insert into entries_with_categories (id, account_id, date, category_id, amount, time)
select e.id, e.account_id, e.date, c.id, e.amount, e.time
from entries e
left join categories c on c.is_income = e.is_income and c.name = e.category;

-- Keep AUTOINCREMENT from reusing IDs of entries deleted before the migration.
insert into sqlite_sequence (name, seq)
select 'entries_with_categories', seq from sqlite_sequence
where name = 'entries'
  and not exists (select 1 from sqlite_sequence where name = 'entries_with_categories');
update sqlite_sequence
set seq = max(seq, coalesce((select seq from sqlite_sequence where name = 'entries'), seq))
where name = 'entries_with_categories';

drop table entries;
alter table entries_with_categories rename to entries;
create index entries_account on entries(account_id);
