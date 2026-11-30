alter table entries add column time text check (
    time glob '[01][0-9]:[0-5][0-9]' or time glob '2[0-3]:[0-5][0-9]'
);
