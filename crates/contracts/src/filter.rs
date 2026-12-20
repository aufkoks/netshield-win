use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::{ContractError, FilterListEntry, UserRule};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResourceType {
    Document,
    Script,
    Image,
    Stylesheet,
    XmlHttpRequest,
    Font,
    Media,
    SubDocument,
    Other,
}

impl Default for ResourceType {
    fn default() -> Self {
        Self::Other
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilterRequest {
    pub url: String,
    pub host: String,
    pub source_url: Option<String>,
    pub resource_type: ResourceType,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FilterAction {
    Allow,
    Block,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilterDecision {
    pub action: FilterAction,
    pub matched_rule: Option<String>,
    pub list_id: Option<String>,
}

impl FilterDecision {
    pub fn allow() -> Self {
        Self {
            action: FilterAction::Allow,
            matched_rule: None,
            list_id: None,
        }
    }

    pub fn allow_with_rule(rule: impl Into<String>, list_id: impl Into<String>) -> Self {
        Self {
            action: FilterAction::Allow,
            matched_rule: Some(rule.into()),
            list_id: Some(list_id.into()),
        }
    }

    pub fn block(rule: impl Into<String>, list_id: impl Into<String>) -> Self {
        Self {
            action: FilterAction::Block,
            matched_rule: Some(rule.into()),
            list_id: Some(list_id.into()),
        }
    }

    pub const fn is_blocked(&self) -> bool {
        matches!(self.action, FilterAction::Block)
    }
}

#[derive(Debug, Clone)]
pub struct HtmlTransformResult {
    pub body: Vec<u8>,
    pub modified: bool,
    pub injected_selectors: usize,
    pub content_encoding_stripped: bool,
}

impl HtmlTransformResult {
    pub fn unchanged(body: Vec<u8>) -> Self {
        Self {
            body,
            modified: false,
            injected_selectors: 0,
            content_encoding_stripped: false,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FilterStats {
    pub active_rules: usize,
    pub active_lists: usize,
    pub cosmetic_enabled: bool,
    pub engine_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ListUpdateItem {
    pub id: String,
    pub name: String,
    pub updated: bool,
    pub not_modified: bool,
    pub rule_count: usize,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ListUpdateReport {
    pub items: Vec<ListUpdateItem>,
    pub total_active_rules: usize,
}

#[async_trait]
pub trait FilterEngine: Send + Sync {
    fn evaluate(&self, req: &FilterRequest) -> FilterDecision;

    fn transform_html(
        &self,
        url: &str,
        content_type: &str,
        content_encoding: Option<&str>,
        body: Vec<u8>,
    ) -> HtmlTransformResult;

    async fn reload_lists(&self, lists: &[FilterListEntry]) -> Result<FilterStats, ContractError>;

    async fn update_lists_now(
        &self,
        lists: &mut [FilterListEntry],
    ) -> Result<ListUpdateReport, ContractError>;

    fn set_user_rules(&self, rules: Vec<UserRule>) -> Result<(), ContractError>;

    fn set_cosmetic_enabled(&self, enabled: bool);

    fn stats(&self) -> FilterStats;
}
