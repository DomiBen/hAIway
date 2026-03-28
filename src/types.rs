use serde::{Deserialize, Serialize};

/// A single model entry, matching the OpenAI /v1/models response format.
#[derive(Deserialize, Serialize, Clone)]
pub struct ModelObject {
    pub id: String,
    pub object: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owned_by: Option<String>,
}
