//! What a call cost, from the prices in config.

use std::collections::BTreeMap;

use crate::types::Usage;

/// What one model charges, in US dollars per million tokens.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Price {
    /// Prompt tokens not read from the cache.
    pub input: f64,
    /// Prompt tokens read from the cache. Unset means a tenth of `input`.
    pub cached_input: Option<f64>,
    /// Prompt tokens written to the cache. Unset means 1.25 times `input`.
    pub cache_write: Option<f64>,
    pub output: f64,
}

/// Prices per model name.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PriceTable(BTreeMap<String, Price>);

impl PriceTable {
    pub fn new(prices: BTreeMap<String, Price>) -> Self {
        Self(prices)
    }

    /// Cost in millionths of a US dollar, or `None` when the model has no
    /// price. A model name the provider reports with a date or version
    /// suffix falls back to the configured name it starts with.
    pub fn cost_micro_usd(&self, model: &str, usage: &Usage) -> Option<u64> {
        let price = self.0.get(model).or_else(|| {
            self.0
                .iter()
                .filter(|(name, _)| model.starts_with(name.as_str()))
                .max_by_key(|(name, _)| name.len())
                .map(|(_, price)| price)
        })?;
        // Dollars per million tokens is the same number as micro-dollars per token.
        let cached = price.cached_input.unwrap_or(price.input * 0.1);
        let write = price.cache_write.unwrap_or(price.input * 1.25);
        #[allow(clippy::cast_precision_loss)]
        let total = usage.input as f64 * price.input
            + usage.cached_input as f64 * cached
            + usage.cache_write as f64 * write
            + usage.output as f64 * price.output;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        Some(total.max(0.0).round() as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> PriceTable {
        PriceTable::new(BTreeMap::from([
            (
                "claude-opus-5-5".to_owned(),
                Price {
                    input: 4.0,
                    cached_input: Some(0.2),
                    cache_write: None,
                    output: 20.0,
                },
            ),
            (
                "cheap".to_owned(),
                Price {
                    input: 0.1,
                    output: 0.5,
                    ..Price::default()
                },
            ),
        ]))
    }

    #[test]
    fn costs_add_up_per_kind_of_token() {
        let usage = Usage {
            input: 1_000,
            cached_input: 10_000,
            cache_write: 2_000,
            output: 500,
        };
        // 1000*4 + 10000*0.2 + 2000*5 + 500*20 = 4000 + 2000 + 10000 + 10000
        assert_eq!(
            table().cost_micro_usd("claude-opus-5-5", &usage),
            Some(26_000)
        );
    }

    #[test]
    fn unset_cache_prices_follow_the_input_price() {
        let usage = Usage {
            input: 0,
            cached_input: 1_000,
            cache_write: 1_000,
            output: 0,
        };
        // 1000*0.01 + 1000*0.125
        assert_eq!(table().cost_micro_usd("cheap", &usage), Some(135));
    }

    #[test]
    fn suffixed_names_and_unknown_models() {
        let usage = Usage {
            output: 1_000_000,
            ..Usage::default()
        };
        assert_eq!(
            table().cost_micro_usd("cheap-2026-12-01", &usage),
            Some(500_000)
        );
        assert_eq!(table().cost_micro_usd("mystery", &usage), None);
    }
}
