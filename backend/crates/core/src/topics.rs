use uuid::Uuid;

/// Things about one person: a device was signed out, a workspace was joined or left.
pub fn user(id: Uuid) -> String {
    format!("user/{id}/events")
}

/// Changes to the data in one workspace.
pub fn workspace(id: Uuid) -> String {
    format!("workspace/{id}/events")
}
