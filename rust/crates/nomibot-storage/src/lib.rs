//! Local SQLite storage (WAL + FTS5 + vector BLOB hybrid recall + sandboxed agent tables).

pub mod agent_tables;
mod artifact_approvals;
mod artifact_exports;
mod artifacts;
mod automations;
mod crew_packages;
pub mod database;
mod executions;
mod organization;
mod overview;
mod plans;
pub mod repo;
mod schedule;
mod tasks;
mod usage;
pub mod vector;

pub use agent_tables::{AgentTableSandbox, MAX_TABLE_BYTES, MAX_TABLE_ROWS};
pub use artifacts::{ArtifactVersionInput, NewArtifactInput};
pub use automations::DueTriggers;
pub use crew_packages::StoredCrewPackage;
pub use database::{migrate, Storage, CURRENT_SCHEMA_VERSION};
pub use executions::{ExecutionOperation, MAX_EXECUTION_CHECKPOINT_BYTES, MAX_EXECUTION_LEASE_MS};
pub use repo::{hash_token, now_ms};
pub use tasks::TaskCommandResult;
pub use vector::{cosine_similarity, decode_embedding, encode_embedding, rrf_score};
