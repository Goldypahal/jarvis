//! Multi-user workspace RBAC, policy profiles, and isolated agent profiles
//! (`FR-002`, `FR-005`, `FR-035`).

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::{Principal, Risk, Role, Scope};

/// Reusable security/governance posture bound to a workspace or agent profile (`FR-035`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PolicyProfile {
    Strict,
    Standard,
    EnterpriseAudited,
    Custom {
        name: String,
        default_offline: bool,
        allow_shell: bool,
        require_approval_above: Risk,
    },
}

/// Isolated specialist agent profile scoped to a single workspace (`FR-005`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IsolatedAgentProfile {
    pub agent_id: String,
    pub workspace_id: String,
    pub memory_namespace: String,
    pub session_prefix: String,
    pub policy_profile: PolicyProfile,
    pub allowed_tools: Vec<String>,
}

impl IsolatedAgentProfile {
    pub fn new(
        agent_id: impl Into<String>,
        workspace_id: impl Into<String>,
        policy_profile: PolicyProfile,
        allowed_tools: Vec<String>,
    ) -> Self {
        let aid = agent_id.into();
        let wid = workspace_id.into();
        Self {
            memory_namespace: format!("ws:{wid}:agent:{aid}"),
            session_prefix: format!("{wid}/{aid}/"),
            agent_id: aid,
            workspace_id: wid,
            policy_profile,
            allowed_tools,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Workspace {
    pub id: String,
    pub policy_profile: PolicyProfile,
}

/// Multi-tenant workspace RBAC and isolated agent registry (`FR-002`, `FR-005`, `FR-035`).
#[derive(Debug, Default)]
pub struct WorkspaceManager {
    workspaces: HashMap<String, Workspace>,
    members: HashMap<(String, String), Role>,
    agent_profiles: HashMap<(String, String), IsolatedAgentProfile>,
}

impl WorkspaceManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn create_workspace(
        &mut self,
        workspace_id: impl Into<String>,
        owner_id: impl Into<String>,
        policy_profile: PolicyProfile,
    ) -> Principal {
        let wid = workspace_id.into();
        let oid = owner_id.into();
        self.workspaces.insert(
            wid.clone(),
            Workspace {
                id: wid.clone(),
                policy_profile,
            },
        );
        self.members.insert((wid.clone(), oid.clone()), Role::Owner);
        Principal::new(oid, Role::Owner, wid)
    }

    /// Assigns `role` to `target_user_id` inside `workspace_id` if `actor` has `Scope::AdminPolicy`
    /// in that workspace. Only `Owner` may grant `Role::Owner`.
    pub fn assign_role(
        &mut self,
        actor: &Principal,
        workspace_id: &str,
        target_user_id: impl Into<String>,
        role: Role,
    ) -> Result<(), String> {
        if actor.workspace_id != workspace_id {
            return Err("cross-workspace role assignment denied".into());
        }
        let actor_role = self
            .members
            .get(&(workspace_id.to_string(), actor.id.clone()))
            .copied()
            .ok_or_else(|| "actor is not a member of workspace".to_string())?;
        if !actor_role.permits_scope(Scope::AdminPolicy) {
            return Err("actor lacks AdminPolicy permission".into());
        }
        if role == Role::Owner && actor_role != Role::Owner {
            return Err("only Owner may assign Owner role".into());
        }
        self.members
            .insert((workspace_id.to_string(), target_user_id.into()), role);
        Ok(())
    }

    /// Authorizes `user_id` for `scope` inside `workspace_id`, returning a bound `Principal`.
    pub fn authorize_member(
        &self,
        user_id: &str,
        workspace_id: &str,
        scope: Scope,
    ) -> Result<Principal, String> {
        let role = self
            .members
            .get(&(workspace_id.to_string(), user_id.to_string()))
            .copied()
            .ok_or_else(|| {
                format!("user '{user_id}' has no access to workspace '{workspace_id}'")
            })?;
        if !role.permits_scope(scope) {
            return Err(format!("role '{role:?}' does not permit scope '{scope:?}'"));
        }
        Ok(Principal::new(user_id, role, workspace_id))
    }

    pub fn register_agent_profile(
        &mut self,
        actor: &Principal,
        profile: IsolatedAgentProfile,
    ) -> Result<(), String> {
        let auth = self.authorize_member(&actor.id, &profile.workspace_id, Scope::AdminPolicy)?;
        if auth.workspace_id != actor.workspace_id {
            return Err("cross-workspace agent registration denied".into());
        }
        self.agent_profiles.insert(
            (profile.workspace_id.clone(), profile.agent_id.clone()),
            profile,
        );
        Ok(())
    }

    pub fn get_agent_profile(
        &self,
        actor: &Principal,
        workspace_id: &str,
        agent_id: &str,
    ) -> Result<&IsolatedAgentProfile, String> {
        if actor.workspace_id != workspace_id {
            return Err("cross-workspace agent profile access denied".into());
        }
        let _ = self.authorize_member(&actor.id, workspace_id, Scope::ReadWorkspace)?;
        self.agent_profiles
            .get(&(workspace_id.to_string(), agent_id.to_string()))
            .ok_or_else(|| format!("agent profile '{agent_id}' not found"))
    }
}
