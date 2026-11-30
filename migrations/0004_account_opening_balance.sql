alter table accounts add column opening_balance integer not null default 0
    check (typeof(opening_balance) = 'integer');
