//! Native live-World membership intent. These selectors never authenticate a caller.
use super::*;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NativeLaneWorldRefV1 {
    pub backend_id: String,
    pub world_id: String,
    pub generation: u64,
    pub incarnation: String,
}
impl NativeLaneWorldRefV1 {
    pub fn validate(&self) -> Result<(), &'static str> {
        let hex = |s: &str| {
            s.len() == 32
                && s.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        };
        if self.backend_id == "linux_local"
            && self.world_id.strip_prefix("wld_lane_").is_some_and(hex)
            && self.generation == 1
            && hex(&self.incarnation)
        {
            Ok(())
        } else {
            Err("unsupported native World reference")
        }
    }
}
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NativeLaneWorldSelectionV1 {
    pub world: NativeLaneWorldRefV1,
    pub lane: WorkspaceLaneMetadataRefV1,
    pub association_incarnation: String,
    pub association_revision: u64,
}
impl NativeLaneWorldSelectionV1 {
    pub fn validate_for(&self, resource: &WorkspaceLaneResourceV1) -> Result<(), &'static str> {
        self.world.validate()?;
        self.lane.validate_for(resource)?;
        if exact_id(&self.association_incarnation, "asi_") && self.association_revision > 0 {
            Ok(())
        } else {
            Err("invalid native association selection")
        }
    }
}
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum NativeLaneWorldOperationV1 {
    Create {
        operation_key: String,
    },
    Bind {
        operation_key: String,
        world: NativeLaneWorldRefV1,
        lane: WorkspaceLaneMetadataRefV1,
    },
    Move {
        operation_key: String,
        selected: NativeLaneWorldSelectionV1,
        destination: WorkspaceLaneMetadataRefV1,
    },
    Get {
        world: NativeLaneWorldRefV1,
    },
    List {
        lane: Option<WorkspaceLaneMetadataRefV1>,
        cut: Option<String>,
        after: Option<String>,
        limit: u16,
    },
    Inspect {
        operation_key: String,
        selected: NativeLaneWorldSelectionV1,
    },
    Retire {
        operation_key: String,
        world: NativeLaneWorldRefV1,
        selected: Option<NativeLaneWorldSelectionV1>,
    },
    Original {
        operation_key: String,
        world: Option<NativeLaneWorldRefV1>,
    },
    Recover {
        operation_key: String,
        world: Option<NativeLaneWorldRefV1>,
    },
    History {
        world: NativeLaneWorldRefV1,
        after_revision: u64,
        limit: u16,
    },
}
impl NativeLaneWorldOperationV1 {
    pub fn changes_owner(&self) -> bool {
        !matches!(
            self,
            Self::Get { .. } | Self::List { .. } | Self::Original { .. } | Self::History { .. }
        )
    }
    pub fn operation_key(&self) -> Option<&str> {
        match self {
            Self::Create { operation_key }
            | Self::Bind { operation_key, .. }
            | Self::Move { operation_key, .. }
            | Self::Inspect { operation_key, .. }
            | Self::Retire { operation_key, .. }
            | Self::Original { operation_key, .. }
            | Self::Recover { operation_key, .. } => Some(operation_key),
            _ => None,
        }
    }
}
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NativeLaneWorldRequestV1 {
    pub schema_version: u32,
    pub resource: WorkspaceLaneResourceV1,
    pub operation: NativeLaneWorldOperationV1,
}
impl NativeLaneWorldRequestV1 {
    /// Validate shape only; actual native identity, grants and custody are owner-derived.
    /// ```
    /// use transport_api_types::*;
    /// let request=NativeLaneWorldRequestV1{schema_version:1,resource:WorkspaceLaneResourceV1{
    /// workspace_path:"/workspace".into(),workspace_ref:format!("ws_{}","a".repeat(64)),
    /// workspace_incarnation:format!("wsi_{}","b".repeat(64))},operation:NativeLaneWorldOperationV1::Create{operation_key:"first".into()}};
    /// assert!(request.validate().is_ok());
    /// ```
    pub fn validate(&self) -> Result<(), &'static str> {
        WorkspaceLanesRequestV1 {
            schema_version: self.schema_version,
            resource: self.resource.clone(),
            operation: WorkspaceLanesOperationV1::List {
                cut: None,
                after: None,
                limit: 1,
            },
        }
        .validate()?;
        if self.operation.operation_key().is_some_and(|k| {
            k.is_empty()
                || k.len() > 128
                || !k
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        }) {
            return Err("invalid native operation key");
        }
        use NativeLaneWorldOperationV1::*;
        match &self.operation {
            Create { .. } => Ok(()),
            Bind { world, lane, .. } => {
                world.validate()?;
                lane.validate_for(&self.resource)
            }
            Move {
                selected,
                destination,
                ..
            } => {
                selected.validate_for(&self.resource)?;
                destination.validate_for(&self.resource)
            }
            Get { world } => world.validate(),
            Inspect { selected, .. } => selected.validate_for(&self.resource),
            Retire {
                world, selected, ..
            } => {
                world.validate()?;
                if let Some(selected) = selected {
                    selected.validate_for(&self.resource)?;
                    if selected.world != *world {
                        return Err("retirement World differs");
                    }
                }
                Ok(())
            }
            Original { world, .. } | Recover { world, .. } => world
                .as_ref()
                .map_or(Ok(()), NativeLaneWorldRefV1::validate),
            History { world, limit, .. } => {
                world.validate()?;
                if (1..=100).contains(limit) {
                    Ok(())
                } else {
                    Err("invalid history limit")
                }
            }
            List {
                lane,
                cut,
                after,
                limit,
            } => {
                if let Some(lane) = lane {
                    lane.validate_for(&self.resource)?;
                }
                if !(1..=100).contains(limit)
                    || cut.as_ref().is_some_and(|c| {
                        c.len() != 64
                            || !c
                                .bytes()
                                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
                    })
                    || after.as_ref().is_some_and(|s| {
                        s.strip_prefix("wld_lane_").is_none_or(|suffix| {
                            suffix.len() != 32
                                || !suffix
                                    .bytes()
                                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                        })
                    })
                    || after.is_some() && cut.is_none()
                {
                    return Err("invalid World page");
                }
                Ok(())
            }
        }
    }
}
/// CLI supplies its actual carrier; service independently authenticates the accepted peer/home.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NativeLaneWorldEnvelopeV1 {
    pub native_context: crate::InstallBootstrapContextCarrierV1,
    pub request: NativeLaneWorldRequestV1,
}
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NativeLaneWorldStatusV1 {
    Creating,
    Unbound,
    Associated,
    LaunchPending,
    Retiring,
    Retired,
}
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NativeLaneWorldObservationV1 {
    pub world: NativeLaneWorldRefV1,
    pub status: NativeLaneWorldStatusV1,
    pub selection: Option<NativeLaneWorldSelectionV1>,
    pub owner_revision: u64,
}
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum NativeLaneWorldOutcomeV1 {
    Created {
        world: NativeLaneWorldRefV1,
    },
    Bound {
        selected: NativeLaneWorldSelectionV1,
    },
    Moved {
        previous: NativeLaneWorldSelectionV1,
        selected: NativeLaneWorldSelectionV1,
    },
    Inspected {
        selected: NativeLaneWorldSelectionV1,
        exit_code: i32,
        view_metadata: String,
        process_telemetry: crate::ProcessTelemetry,
    },
    InterruptedInspection {
        selected: NativeLaneWorldSelectionV1,
        outcome_unknown: bool,
        descendants_drained: bool,
        readonly_state_preserved: bool,
    },
    NotLaunched {
        selected: NativeLaneWorldSelectionV1,
    },
    Retired {
        world: NativeLaneWorldRefV1,
    },
}
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NativeLaneWorldResultV1 {
    pub operation_key: String,
    pub owner_revision: u64,
    pub outcome: NativeLaneWorldOutcomeV1,
}
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum NativeLaneWorldResponseV1 {
    Applied {
        result: NativeLaneWorldResultV1,
    },
    Original {
        result: NativeLaneWorldResultV1,
    },
    Current {
        world: NativeLaneWorldObservationV1,
    },
    Listed {
        cut: String,
        worlds: Vec<NativeLaneWorldObservationV1>,
        next_after: Option<String>,
    },
    History {
        entries: Vec<NativeLaneWorldResultV1>,
        next_after_revision: Option<u64>,
    },
    Refused {
        reason: WorkspaceLanesRefusalV1,
    },
    Busy,
    Uncertain {
        operation_key: String,
        world: Option<NativeLaneWorldRefV1>,
    },
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn test_native_lane_world_intent_has_no_actor_command_or_legacy_producer() {
        let body = serde_json::json!({"schema_version":1,"resource":{"workspace_path":"/workspace","workspace_ref":format!("ws_{}","a".repeat(64)),"workspace_incarnation":format!("wsi_{}","b".repeat(64))},"operation":{"kind":"create","operation_key":"first"}});
        let request: NativeLaneWorldRequestV1 = serde_json::from_value(body.clone()).unwrap();
        request.validate().unwrap();
        let mut actor = body.clone();
        actor["actor_uid"] = serde_json::json!(0);
        assert!(serde_json::from_value::<NativeLaneWorldRequestV1>(actor).is_err());
        let mut command = body;
        command["operation"] = serde_json::json!({"kind":"execute","command":"true"});
        assert!(serde_json::from_value::<NativeLaneWorldRequestV1>(command).is_err());
    }
}
