-- 0004 (plan task W4): one row per model call, for the usage page and budgets
-- (W10). Cost is in millionths of a US dollar so sums stay exact; it is NULL
-- when config has no price for the model.

CREATE TABLE usage (
    id                  INTEGER PRIMARY KEY,
    user_id             TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    conversation_id     TEXT REFERENCES conversations (id) ON DELETE SET NULL,
    message_id          TEXT REFERENCES messages (id) ON DELETE SET NULL,
    provider            TEXT NOT NULL,
    model               TEXT NOT NULL,
    input_tokens        INTEGER NOT NULL CHECK (input_tokens >= 0),
    cached_input_tokens INTEGER NOT NULL CHECK (cached_input_tokens >= 0),
    cache_write_tokens  INTEGER NOT NULL CHECK (cache_write_tokens >= 0),
    output_tokens       INTEGER NOT NULL CHECK (output_tokens >= 0),
    cost_micro_usd      INTEGER CHECK (cost_micro_usd >= 0),
    created_at          TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
) STRICT;

CREATE INDEX usage_by_user_time ON usage (user_id, created_at);
