alter table accounts
    add column currency text not null default 'RUR' check (currency in ('RUR', 'USD', 'EUR'));
