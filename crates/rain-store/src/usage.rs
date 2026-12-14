//! The `usage` table: what each model call used and cost.

use rain_types::{ConversationId, MessageId, UserId};
use sqlx::SqlitePool;

use crate::StoreError;

/// One model call to record.
#[derive(Debug, Clone, Default)]
pub struct NewUsage<'a> {
    pub user_id: Option<UserId>,
    pub conversation_id: Option<ConversationId>,
    pub message_id: Option<MessageId>,
    pub provider: &'a str,
    pub model: &'a str,
    pub input_tokens: u64,
    pub cached_input_tokens: u64,
    pub cache_write_tokens: u64,
    pub output_tokens: u64,
    /// Millionths of a US dollar; `None` when the model has no price.
    pub cost_micro_usd: Option<u64>,
}

/// Totals over a stretch of time.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UsageTotals {
    pub calls: u64,
    pub input_tokens: u64,
    pub cached_input_tokens: u64,
    pub cache_write_tokens: u64,
    pub output_tokens: u64,
    /// Sum of the calls that had a price.
    pub cost_micro_usd: u64,
    /// Calls with no price, so the cost above is a floor.
    pub unpriced_calls: u64,
}

fn to_db(n: u64) -> Result<i64, StoreError> {
    i64::try_from(n).map_err(|_| StoreError::Corrupt(format!("count {n} is too large to store")))
}

fn from_db(n: i64) -> u64 {
    u64::try_from(n).unwrap_or(0)
}

/// Record one call.
pub async fn record_usage(pool: &SqlitePool, usage: NewUsage<'_>) -> Result<(), StoreError> {
    let user_id = usage
        .user_id
        .ok_or_else(|| StoreError::Corrupt("a usage row needs a user".into()))?;
    sqlx::query(
        "INSERT INTO usage
             (user_id, conversation_id, message_id, provider, model, input_tokens,
              cached_input_tokens, cache_write_tokens, output_tokens, cost_micro_usd)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(user_id.to_string())
    .bind(usage.conversation_id.map(|id| id.to_string()))
    .bind(usage.message_id.map(|id| id.to_string()))
    .bind(usage.provider)
    .bind(usage.model)
    .bind(to_db(usage.input_tokens)?)
    .bind(to_db(usage.cached_input_tokens)?)
    .bind(to_db(usage.cache_write_tokens)?)
    .bind(to_db(usage.output_tokens)?)
    .bind(usage.cost_micro_usd.map(to_db).transpose()?)
    .execute(pool)
    .await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
struct TotalsRow {
    calls: i64,
    input_tokens: i64,
    cached_input_tokens: i64,
    cache_write_tokens: i64,
    output_tokens: i64,
    cost_micro_usd: i64,
    unpriced_calls: i64,
}

/// A user's totals for calls made at or after `since` (RFC 3339 UTC).
pub async fn usage_since(
    pool: &SqlitePool,
    user_id: UserId,
    since: &str,
) -> Result<UsageTotals, StoreError> {
    let row: TotalsRow = sqlx::query_as(
        "SELECT COUNT(*) AS calls,
                COALESCE(SUM(input_tokens), 0) AS input_tokens,
                COALESCE(SUM(cached_input_tokens), 0) AS cached_input_tokens,
                COALESCE(SUM(cache_write_tokens), 0) AS cache_write_tokens,
                COALESCE(SUM(output_tokens), 0) AS output_tokens,
                COALESCE(SUM(cost_micro_usd), 0) AS cost_micro_usd,
                COALESCE(SUM(cost_micro_usd IS NULL), 0) AS unpriced_calls
         FROM usage
         WHERE user_id = ? AND created_at >= ?",
    )
    .bind(user_id.to_string())
    .bind(since)
    .fetch_one(pool)
    .await?;
    Ok(UsageTotals {
        calls: from_db(row.calls),
        input_tokens: from_db(row.input_tokens),
        cached_input_tokens: from_db(row.cached_input_tokens),
        cache_write_tokens: from_db(row.cache_write_tokens),
        output_tokens: from_db(row.output_tokens),
        cost_micro_usd: from_db(row.cost_micro_usd),
        unpriced_calls: from_db(row.unpriced_calls),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connect_in_memory;
    use crate::conversations::create_conversation;
    use crate::users::create_user;

    #[tokio::test]
    async fn calls_add_up_and_unpriced_ones_are_counted() {
        let pool = connect_in_memory().await.expect("db");
        let user = create_user(&pool, "Owner").await.expect("user");
        let other = create_user(&pool, "Other").await.expect("other");
        let convo = create_conversation(&pool, user.id, "Hi")
            .await
            .expect("convo");

        let call = |user_id, cost| NewUsage {
            user_id: Some(user_id),
            conversation_id: Some(convo.id),
            provider: "anthropic",
            model: "claude-haiku-5-5",
            input_tokens: 10,
            cached_input_tokens: 100,
            cache_write_tokens: 1,
            output_tokens: 5,
            cost_micro_usd: cost,
            ..NewUsage::default()
        };
        record_usage(&pool, call(user.id, Some(250)))
            .await
            .expect("1");
        record_usage(&pool, call(user.id, None)).await.expect("2");
        record_usage(&pool, call(other.id, Some(999)))
            .await
            .expect("3");

        let totals = usage_since(&pool, user.id, "2000-01-01T00:00:00Z")
            .await
            .expect("totals");
        assert_eq!(
            totals,
            UsageTotals {
                calls: 2,
                input_tokens: 20,
                cached_input_tokens: 200,
                cache_write_tokens: 2,
                output_tokens: 10,
                cost_micro_usd: 250,
                unpriced_calls: 1,
            }
        );
        let later = usage_since(&pool, user.id, "2999-01-01T00:00:00Z")
            .await
            .expect("none");
        assert_eq!(later, UsageTotals::default());
    }

    #[tokio::test]
    async fn deleting_a_conversation_keeps_its_cost() {
        let pool = connect_in_memory().await.expect("db");
        let user = create_user(&pool, "Owner").await.expect("user");
        let convo = create_conversation(&pool, user.id, "Hi")
            .await
            .expect("convo");
        record_usage(
            &pool,
            NewUsage {
                user_id: Some(user.id),
                conversation_id: Some(convo.id),
                provider: "p",
                model: "m",
                cost_micro_usd: Some(7),
                ..NewUsage::default()
            },
        )
        .await
        .expect("record");
        crate::conversations::delete_conversation(&pool, user.id, convo.id)
            .await
            .expect("delete");
        let totals = usage_since(&pool, user.id, "2000-01-01T00:00:00Z")
            .await
            .expect("totals");
        assert_eq!(totals.cost_micro_usd, 7);
    }
}
