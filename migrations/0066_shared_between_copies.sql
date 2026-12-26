-- What several copies of the DM service agree on while they run side by side. Both tables hold
-- only what is true for seconds or minutes: they may be emptied at any time, and the version
-- before this one, which does not know them, runs on this schema unchanged.

-- Who does a piece of work now: one render of the same audio, one renewal of a proof, one
-- maintenance pass a minute. A copy that stops without giving its lease back loses it at
-- expires_at. A row also remembers for a while that a proof has ended.
CREATE TABLE dm.leases (
    name text PRIMARY KEY CONSTRAINT leases_name CHECK (char_length(name) BETWEEN 1 AND 300),
    holder uuid NOT NULL,
    expires_at timestamptz NOT NULL
);

-- Limits of the whole service, which refill by the second (the account lookups that Silicon
-- Accounts allows DM in a minute).
CREATE TABLE dm.shared_budgets (
    name text PRIMARY KEY CONSTRAINT shared_budgets_name CHECK (char_length(name) BETWEEN 1 AND 100),
    tokens double precision NOT NULL,
    refreshed_at timestamptz NOT NULL
);
