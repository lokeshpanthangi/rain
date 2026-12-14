//! The set of providers the server can use, built from config and env.

use std::collections::BTreeMap;
use std::sync::Arc;

use rain_config::LlmConfig;

use crate::anthropic::Anthropic;
use crate::cost::{Price, PriceTable};
use crate::error::LlmError;
use crate::openai::{GEMINI_BASE_URL, OPENAI_BASE_URL, OpenAiCompatible};
use crate::provider::{ApiKey, DeltaStream, Provider};
use crate::router::{ModelRef, Router, TaskKind};
use crate::types::{Completion, Request};

/// A finished call, with what it cost.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub provider: String,
    /// The model asked for (the reply's own model name is in `completion`).
    pub model: String,
    pub completion: Completion,
    /// Millionths of a US dollar; `None` when the model has no price.
    pub cost_micro_usd: Option<u64>,
}

/// Every configured provider, the router and the price table.
#[derive(Debug, Clone)]
pub struct Llm {
    providers: BTreeMap<String, Arc<dyn Provider>>,
    router: Router,
    prices: PriceTable,
    max_tokens: u32,
}

impl Llm {
    /// Build from config, reading keys through `env` (normally
    /// `std::env::var`). Providers with no key are left out. Returns `None`
    /// when the cheap model's provider is missing, since nothing could answer.
    pub fn from_config(
        config: &LlmConfig,
        env: impl Fn(&str) -> Option<String>,
    ) -> Result<Option<Self>, LlmError> {
        let router = Router {
            cheap: config.cheap.parse()?,
            strong: config.strong.parse()?,
        };
        let key = |name: &str| env(name).and_then(ApiKey::new);
        let mut providers: BTreeMap<String, Arc<dyn Provider>> = BTreeMap::new();
        if let Some(k) = key("ANTHROPIC_API_KEY") {
            providers.insert(
                "anthropic".into(),
                Arc::new(Anthropic::new(config.anthropic_base_url.clone(), k)),
            );
        }
        let openai_base = env("OPENAI_BASE_URL").filter(|v| !v.trim().is_empty());
        let openai_key = key("OPENAI_API_KEY");
        if openai_key.is_some() || openai_base.is_some() {
            let base = openai_base.unwrap_or_else(|| OPENAI_BASE_URL.to_owned());
            providers.insert(
                "openai".into(),
                Arc::new(OpenAiCompatible::new("openai", base, openai_key)),
            );
        }
        if let Some(k) = key("GEMINI_API_KEY") {
            providers.insert(
                "gemini".into(),
                Arc::new(OpenAiCompatible::new("gemini", GEMINI_BASE_URL, Some(k))),
            );
        }
        if !providers.contains_key(&router.cheap.provider) {
            return Ok(None);
        }
        if !providers.contains_key(&router.strong.provider) {
            tracing::warn!(
                strong = %router.strong,
                "no key for the strong model's provider; harder tasks will fail"
            );
        }
        Ok(Some(Self {
            providers,
            router,
            prices: PriceTable::new(
                config
                    .prices
                    .iter()
                    .map(|(model, p)| {
                        let price = Price {
                            input: p.input,
                            cached_input: p.cached_input,
                            cache_write: p.cache_write,
                            output: p.output,
                        };
                        (model.clone(), price)
                    })
                    .collect(),
            ),
            max_tokens: config.max_tokens,
        }))
    }

    /// Build from parts, for tests and custom setups.
    pub fn new(
        providers: Vec<Arc<dyn Provider>>,
        router: Router,
        prices: PriceTable,
        max_tokens: u32,
    ) -> Self {
        Self {
            providers: providers
                .into_iter()
                .map(|p| (p.name().to_owned(), p))
                .collect(),
            router,
            prices,
            max_tokens,
        }
    }

    pub fn router(&self) -> &Router {
        &self.router
    }

    /// The provider and request for a task, with the model and token limit filled in.
    fn prepare(
        &self,
        task: TaskKind,
        mut request: Request,
    ) -> Result<(&ModelRef, &Arc<dyn Provider>, Request), LlmError> {
        let model = self.router.pick(task);
        let provider = self
            .providers
            .get(&model.provider)
            .ok_or_else(|| LlmError::UnknownProvider(model.provider.clone()))?;
        request.model.clone_from(&model.model);
        request.max_tokens = request.max_tokens.min(self.max_tokens);
        Ok((model, provider, request))
    }

    /// Ask the routed model for a whole reply, and price it.
    pub async fn complete(&self, task: TaskKind, request: Request) -> Result<Answer, LlmError> {
        let (model, provider, request) = self.prepare(task, request)?;
        let completion = provider.complete(&request).await?;
        let cost_micro_usd = self.cost_micro_usd(&model.model, &completion);
        Ok(Answer {
            provider: model.provider.clone(),
            model: model.model.clone(),
            completion,
            cost_micro_usd,
        })
    }

    /// Ask the routed model for a streamed reply. Price it afterwards with
    /// [`Llm::price`] once [`crate::Delta::Finished`] arrives.
    pub fn stream(
        &self,
        task: TaskKind,
        request: Request,
    ) -> Result<(ModelRef, DeltaStream), LlmError> {
        let (model, provider, request) = self.prepare(task, request)?;
        Ok((model.clone(), provider.stream(&request)))
    }

    /// Cost of a call in millionths of a US dollar.
    pub fn price(&self, model: &str, usage: &crate::Usage) -> Option<u64> {
        self.prices.cost_micro_usd(model, usage)
    }

    fn cost_micro_usd(&self, asked_for: &str, completion: &Completion) -> Option<u64> {
        // Prefer the model that actually answered (a fallback may have stepped in).
        self.prices
            .cost_micro_usd(&completion.model, &completion.usage)
            .or_else(|| self.prices.cost_micro_usd(asked_for, &completion.usage))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |name| {
            pairs
                .iter()
                .find(|(k, _)| *k == name)
                .map(|(_, v)| (*v).to_owned())
        }
    }

    #[test]
    fn no_key_for_the_cheap_model_means_no_llm() {
        let config = LlmConfig::default();
        assert!(Llm::from_config(&config, env(&[])).expect("ok").is_none());
        assert!(
            Llm::from_config(&config, env(&[("ANTHROPIC_API_KEY", " ")]))
                .expect("ok")
                .is_none(),
            "a blank key counts as unset"
        );
        assert!(
            Llm::from_config(&config, env(&[("ANTHROPIC_API_KEY", "sk")]))
                .expect("ok")
                .is_some()
        );
    }

    #[test]
    fn a_base_url_alone_sets_up_a_local_server() {
        let config = LlmConfig {
            cheap: "openai/llama3".into(),
            ..LlmConfig::default()
        };
        let llm = Llm::from_config(
            &config,
            env(&[("OPENAI_BASE_URL", "http://localhost:11434/v1")]),
        )
        .expect("ok")
        .expect("llm");
        assert!(llm.providers.contains_key("openai"));
        assert!(!llm.providers.contains_key("anthropic"));
    }

    #[test]
    fn a_bad_model_reference_is_an_error() {
        let config = LlmConfig {
            cheap: "haiku".into(),
            ..LlmConfig::default()
        };
        assert!(matches!(
            Llm::from_config(&config, env(&[])),
            Err(LlmError::BadModelRef(_))
        ));
    }
}
