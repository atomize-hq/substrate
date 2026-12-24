//! Native Lane metadata API. Selectors are never authentication or execution grants.
use serde::{Deserialize, Serialize};

mod worlds;
pub use worlds::*;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceLaneResourceV1 {
    pub workspace_path: String,
    pub workspace_ref: String,
    pub workspace_incarnation: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceLaneMetadataRefV1 {
    pub workspace_ref: String,
    pub workspace_incarnation: String,
    pub catalog_incarnation: String,
    pub lane_id: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceLaneMetadataV1 {
    pub reference: WorkspaceLaneMetadataRefV1,
    pub metadata_revision: u64,
    pub display_name: String,
    pub purpose: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceLaneListCutV1 {
    pub catalog_incarnation: String,
    pub revision: u64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum WorkspaceLanesOperationV1 {
    Create {
        operation_key: String,
        expected_catalog: Option<String>,
        display_name: String,
        purpose: String,
    },
    Update {
        operation_key: String,
        lane: WorkspaceLaneMetadataRefV1,
        expected_metadata_revision: u64,
        display_name: String,
        purpose: String,
    },
    Get {
        lane: WorkspaceLaneMetadataRefV1,
    },
    List {
        cut: Option<WorkspaceLaneListCutV1>,
        after: Option<String>,
        limit: u16,
    },
    Original {
        operation_key: String,
    },
    History {
        lane: WorkspaceLaneMetadataRefV1,
        after_revision: u64,
        limit: u16,
    },
    Recover {
        operation_key: String,
    },
}

/// Native callers supply intent only. The owner authenticates the invocation and
/// independently reads exact-resource installed-home permissions; this body has no actor/grant.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceLanesRequestV1 {
    pub schema_version: u32,
    pub resource: WorkspaceLaneResourceV1,
    pub operation: WorkspaceLanesOperationV1,
}

impl WorkspaceLanesRequestV1 {
    /// Validate intent shape only; this neither authenticates nor authorizes the caller.
    /// ```
    /// use transport_api_types::*;
    /// let request = WorkspaceLanesRequestV1 { schema_version: 1,
    ///     resource: WorkspaceLaneResourceV1 { workspace_path: "/workspace".into(),
    ///         workspace_ref: format!("ws_{}", "a".repeat(64)),
    ///         workspace_incarnation: format!("wsi_{}", "b".repeat(64)) },
    ///     operation: WorkspaceLanesOperationV1::List { cut: None, after: None, limit: 10 } };
    /// assert!(request.validate().is_ok());
    /// ```
    pub fn validate(&self) -> Result<(), &'static str> {
        let resource = &self.resource;
        let path = std::path::Path::new(&resource.workspace_path);
        if self.schema_version != 1
            || resource.workspace_path.len() > 4096
            || !path.is_absolute()
            || !path.components().all(|p| {
                matches!(
                    p,
                    std::path::Component::RootDir | std::path::Component::Normal(_)
                )
            })
            || !exact_id(&resource.workspace_ref, "ws_")
            || !exact_id(&resource.workspace_incarnation, "wsi_")
        {
            return Err("invalid native Lane resource");
        }
        let key = |s: &str| {
            !s.is_empty()
                && s.len() <= 128
                && s.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.'))
        };
        let text = |name: &str, purpose: &str| {
            !name.is_empty()
                && name.len() <= 128
                && name.trim() == name
                && !name.chars().any(char::is_control)
                && purpose.len() <= 4096
                && !purpose.contains('\0')
        };
        let valid = match &self.operation {
            WorkspaceLanesOperationV1::Create {
                operation_key,
                expected_catalog,
                display_name,
                purpose,
            } => {
                key(operation_key)
                    && expected_catalog
                        .as_ref()
                        .is_none_or(|v| exact_id(v, "lcs_"))
                    && text(display_name, purpose)
            }
            WorkspaceLanesOperationV1::Update {
                operation_key,
                lane,
                expected_metadata_revision,
                display_name,
                purpose,
            } => {
                key(operation_key)
                    && lane.validate_for(resource).is_ok()
                    && *expected_metadata_revision > 0
                    && text(display_name, purpose)
            }
            WorkspaceLanesOperationV1::Get { lane } => lane.validate_for(resource).is_ok(),
            WorkspaceLanesOperationV1::List { cut, after, limit } => {
                (1..=100).contains(limit)
                    && cut
                        .as_ref()
                        .is_none_or(|c| exact_id(&c.catalog_incarnation, "lcs_") && c.revision > 0)
                    && after.as_ref().is_none_or(|v| exact_id(v, "lane_"))
                    && (after.is_none() || cut.is_some())
            }
            WorkspaceLanesOperationV1::Original { operation_key }
            | WorkspaceLanesOperationV1::Recover { operation_key } => key(operation_key),
            WorkspaceLanesOperationV1::History { lane, limit, .. } => {
                lane.validate_for(resource).is_ok() && (1..=100).contains(limit)
            }
        };
        if valid {
            Ok(())
        } else {
            Err("invalid native Lane operation")
        }
    }
}

fn exact_id(value: &str, prefix: &str) -> bool {
    value.strip_prefix(prefix).is_some_and(|suffix| {
        suffix.len() == 64
            && suffix
                .bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
    })
}

impl WorkspaceLaneMetadataRefV1 {
    /// Validate exact metadata-owner identity, never physical World custody.
    pub fn validate_for(&self, resource: &WorkspaceLaneResourceV1) -> Result<(), &'static str> {
        if self.workspace_ref == resource.workspace_ref
            && self.workspace_incarnation == resource.workspace_incarnation
            && exact_id(&self.catalog_incarnation, "lcs_")
            && exact_id(&self.lane_id, "lane_")
        {
            Ok(())
        } else {
            Err("wrong native Lane metadata owner")
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct WorkspaceLaneMutationResultV1 {
    pub operation_key: String,
    pub lane: WorkspaceLaneMetadataV1,
    pub catalog_revision: u64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceLanesRefusalV1 {
    Denied,
    InvalidRequest,
    NotFound,
    Changed,
    Conflict,
    PendingPublication,
    Corrupt,
    Unsupported,
    Capacity,
    Unavailable,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum WorkspaceLanesResponseV1 {
    Uninitialized,
    Applied {
        result: WorkspaceLaneMutationResultV1,
    },
    Original {
        result: WorkspaceLaneMutationResultV1,
    },
    Current {
        lane: WorkspaceLaneMetadataV1,
    },
    Listed {
        cut: WorkspaceLaneListCutV1,
        lanes: Vec<WorkspaceLaneMetadataV1>,
        next_after: Option<String>,
    },
    History {
        entries: Vec<WorkspaceLaneMutationResultV1>,
        next_after_revision: Option<u64>,
    },
    Refused {
        reason: WorkspaceLanesRefusalV1,
    },
    Uncertain {
        operation_key: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn test_stage51_lane_request_has_no_implicit_actor_or_live_binding() {
        let request = WorkspaceLanesRequestV1 {
            schema_version: 1,
            resource: WorkspaceLaneResourceV1 {
                workspace_path: "/workspace".into(),
                workspace_ref: format!("ws_{}", "a".repeat(64)),
                workspace_incarnation: format!("wsi_{}", "b".repeat(64)),
            },
            operation: WorkspaceLanesOperationV1::List {
                cut: None,
                after: None,
                limit: 16,
            },
        };
        assert!(request.validate().is_ok());
        let mut forged = serde_json::to_value(&request).unwrap();
        forged["actor"] = serde_json::json!({"uid":0,"allowed":true});
        assert!(serde_json::from_value::<WorkspaceLanesRequestV1>(forged).is_err());
        let mut unsupported = serde_json::to_value(&request).unwrap();
        unsupported["operation"] = serde_json::json!({"kind":"associate","world_id":"forged"});
        assert!(serde_json::from_value::<WorkspaceLanesRequestV1>(unsupported).is_err());
    }
}
