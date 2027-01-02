use crate::database::{db, Storage};
use nomibot_core::{ChatApproval, CoreError, DecisionKind, PendingDecision, RecentThread};
use rusqlite::params;

impl Storage {
    /// Everything in an organization that waits for a person, oldest first.
    pub fn pending_decisions(
        &self,
        organization_id: &str,
    ) -> Result<Vec<PendingDecision>, CoreError> {
        self.with_conn(|conn| {
            let mut statement = db(
                conn.prepare(
                    "SELECT 'artifact', v.id, a.id, v.version_number, a.project_id, a.title,
                            v.requested_at_ms
                     FROM artifact_approvals v
                     JOIN artifacts a ON a.id = v.artifact_id
                         AND a.current_version = v.version_number
                     JOIN projects p ON p.id = a.project_id
                     WHERE v.status = 'pending' AND p.organization_id = ?1
                     UNION ALL
                     SELECT 'run', r.id, '', 0, m.project_id, m.name, r.created_at_ms
                     FROM automation_runs r
                     JOIN automations m ON m.id = r.automation_id
                     JOIN projects p ON p.id = m.project_id
                     WHERE r.status = 'awaiting_approval' AND p.organization_id = ?1
                     UNION ALL
                     SELECT 'tool', q.request_id, q.tool_name, 0, t.project_id, q.summary,
                            q.created_at_ms
                     FROM approvals q
                     JOIN tasks t ON t.id = q.execution_task_id
                     JOIN projects p ON p.id = t.project_id
                     WHERE q.status = 'pending' AND t.status = 'in_progress'
                         AND p.organization_id = ?1
                     ORDER BY 7",
                ),
                "list pending decisions",
            )?;
            let rows = db(
                statement.query_map(params![organization_id], |row| {
                    let id: String = row.get(1)?;
                    let detail: String = row.get(2)?;
                    Ok(PendingDecision {
                        kind: match row.get::<_, String>(0)?.as_str() {
                            "artifact" => DecisionKind::Artifact {
                                approval_id: id,
                                artifact_id: detail,
                                version: row.get::<_, i64>(3)? as u64,
                            },
                            "run" => DecisionKind::AutomationRun { run_id: id },
                            _ => DecisionKind::Tool {
                                request_id: id,
                                tool_name: detail,
                            },
                        },
                        project_id: row.get(4)?,
                        title: row.get(5)?,
                        requested_at_ms: row.get::<_, i64>(6)? as u64,
                    })
                }),
                "list pending decisions",
            )?;
            db(rows.collect(), "list pending decisions")
        })
    }

    /// Approvals asked for in a conversation rather than by project work, oldest first.
    /// Conversations with every crew member and room, the latest first. One where nothing was said
    /// is left out.
    pub fn recent_threads(&self, limit: u32) -> Result<Vec<RecentThread>, CoreError> {
        self.with_conn(|conn| {
            let mut statement = db(
                conn.prepare(
                    "SELECT m.conversation_id, m.thread_id, c.id IS NOT NULL,
                            COALESCE(c.name, CASE WHEN t.is_main = 0 THEN t.title END, a.name),
                            m.text, m.role = 'user', m.created_at_ms,
                            EXISTS (SELECT 1 FROM approvals p
                                    WHERE p.conversation_id = m.conversation_id
                                      AND p.thread_id = m.thread_id
                                      AND p.status = 'pending' AND p.execution_task_id IS NULL)
                     FROM (SELECT MAX(rowid) AS newest FROM messages
                           GROUP BY conversation_id, thread_id) last
                     JOIN messages m ON m.rowid = last.newest
                     LEFT JOIN channels c ON c.id = m.conversation_id AND c.archived = 0
                     LEFT JOIN agents a ON a.id = m.conversation_id
                     LEFT JOIN threads t ON t.id = m.thread_id
                     WHERE c.id IS NOT NULL OR a.id IS NOT NULL
                     ORDER BY m.created_at_ms DESC, m.rowid DESC
                     LIMIT ?1",
                ),
                "list threads",
            )?;
            let rows = db(
                statement.query_map(params![limit], |row| {
                    Ok(RecentThread {
                        conversation_id: row.get(0)?,
                        thread_id: row.get(1)?,
                        is_room: row.get(2)?,
                        title: row.get(3)?,
                        last: row.get(4)?,
                        from_person: row.get(5)?,
                        updated_at_ms: row.get::<_, i64>(6)? as u64,
                        waiting: row.get(7)?,
                    })
                }),
                "list threads",
            )?;
            db(rows.collect(), "list threads")
        })
    }

    pub fn pending_chat_approvals(&self) -> Result<Vec<ChatApproval>, CoreError> {
        self.with_conn(|conn| {
            let mut statement = db(
                conn.prepare(
                    "SELECT agent_id, conversation_id, thread_id, summary, created_at_ms
                     FROM approvals
                     WHERE status = 'pending' AND execution_task_id IS NULL
                     ORDER BY created_at_ms, rowid",
                ),
                "list pending chat approvals",
            )?;
            let rows = db(
                statement.query_map([], |row| {
                    Ok(ChatApproval {
                        agent_id: row.get(0)?,
                        conversation_id: row.get(1)?,
                        thread_id: row.get(2)?,
                        summary: row.get(3)?,
                        requested_at_ms: row.get::<_, i64>(4)? as u64,
                    })
                }),
                "list pending chat approvals",
            )?;
            db(rows.collect(), "list pending chat approvals")
        })
    }
}
