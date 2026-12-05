use oblivion_policy::workspace::{IsolatedAgentProfile, PolicyProfile, WorkspaceManager};
use oblivion_policy::{Role, Scope};

#[test]
fn workspace_rbac_enforces_roles_and_cross_workspace_isolation() {
    let mut mgr = WorkspaceManager::new();
    let owner_a = mgr.create_workspace("ws-alpha", "alice", PolicyProfile::EnterpriseAudited);
    let owner_b = mgr.create_workspace("ws-beta", "bob", PolicyProfile::Strict);

    // Owner can assign Admin, Developer, Viewer in ws-alpha.
    mgr.assign_role(&owner_a, "ws-alpha", "carol", Role::Admin)
        .unwrap();
    mgr.assign_role(&owner_a, "ws-alpha", "dave", Role::Developer)
        .unwrap();
    mgr.assign_role(&owner_a, "ws-alpha", "eve", Role::Viewer)
        .unwrap();

    // Admin cannot assign Owner.
    let carol = mgr
        .authorize_member("carol", "ws-alpha", Scope::AdminPolicy)
        .unwrap();
    assert!(mgr
        .assign_role(&carol, "ws-alpha", "dave", Role::Owner)
        .is_err());

    // Viewer can read, cannot write or administer.
    assert!(mgr
        .authorize_member("eve", "ws-alpha", Scope::ReadWorkspace)
        .is_ok());
    assert!(mgr
        .authorize_member("eve", "ws-alpha", Scope::WriteWorkspace)
        .is_err());

    // Isolated agent profiles cannot be accessed across workspaces.
    let prof = IsolatedAgentProfile::new(
        "qa-bot",
        "ws-alpha",
        PolicyProfile::Strict,
        vec!["read_file".into()],
    );
    assert_eq!(prof.memory_namespace, "ws:ws-alpha:agent:qa-bot");
    mgr.register_agent_profile(&carol, prof).unwrap();

    assert!(mgr.get_agent_profile(&carol, "ws-alpha", "qa-bot").is_ok());
    assert!(mgr
        .get_agent_profile(&owner_b, "ws-alpha", "qa-bot")
        .is_err());
}
