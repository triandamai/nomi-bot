use crate::database::{db, Storage};
use nomibot_core::{parse_version, CoreError, CrewPackage, SignedCrewPackage};
use rusqlite::{params, OptionalExtension, TransactionBehavior};

pub struct StoredCrewPackage {
    pub signed: SignedCrewPackage,
    pub package: CrewPackage,
    pub installed_project_ids: Vec<String>,
}

fn unreadable() -> CoreError {
    CoreError::runtime("A saved crew package is not readable.", false)
}

impl Storage {
    /// Adds a verified package. Versions never change once saved. When `must_advance` is set,
    /// the version must also be newer than every version this publisher already has.
    pub fn save_crew_package(
        &self,
        signed: &SignedCrewPackage,
        package: &CrewPackage,
        must_advance: bool,
        now_ms: u64,
    ) -> Result<(), CoreError> {
        let signed_json = serde_json::to_string(signed).map_err(|_| unreadable())?;
        self.with_conn_mut(|conn| {
            let tx = db(
                conn.transaction_with_behavior(TransactionBehavior::Immediate),
                "save crew package",
            )?;
            let known: Vec<(String, String)> = {
                let mut statement = db(
                    tx.prepare(
                        "SELECT version, digest FROM crew_packages
                         WHERE publisher = ?1 AND slug = ?2",
                    ),
                    "read crew versions",
                )?;
                let rows = db(
                    statement.query_map(params![package.publisher, package.slug], |row| {
                        Ok((row.get(0)?, row.get(1)?))
                    }),
                    "read crew versions",
                )?;
                db(rows.collect(), "read crew versions")?
            };
            if must_advance
                && known
                    .iter()
                    .any(|(version, _)| parse_version(version) >= parse_version(&package.version))
            {
                return Err(CoreError::validation(
                    Some("version"),
                    "Choose a version newer than the last one you published.",
                ));
            }
            match known
                .iter()
                .find(|(version, _)| *version == package.version)
            {
                Some((_, digest)) if *digest == signed.digest => return Ok(()),
                Some(_) => {
                    return Err(CoreError::conflict(
                        "You already have a different package with this version.",
                        None,
                    ))
                }
                None => {}
            }
            db(
                tx.execute(
                    "INSERT INTO crew_packages
                        (digest, publisher, slug, version, signed_json, added_at_ms)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![
                        signed.digest,
                        package.publisher,
                        package.slug,
                        package.version,
                        signed_json,
                        now_ms as i64
                    ],
                ),
                "save crew package",
            )?;
            db(tx.commit(), "save crew package")
        })
    }

    /// Every saved package, grouped by crew with the newest version first.
    pub fn list_crew_packages(&self) -> Result<Vec<StoredCrewPackage>, CoreError> {
        let rows: Vec<(String, String)> = self.with_conn(|conn| {
            let mut statement = db(
                conn.prepare(
                    "SELECT p.signed_json,
                        (SELECT json_group_array(project_id) FROM crew_installs i
                         WHERE i.digest = p.digest)
                     FROM crew_packages p",
                ),
                "list crew packages",
            )?;
            let rows = db(
                statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?))),
                "list crew packages",
            )?;
            db(rows.collect(), "list crew packages")
        })?;
        let mut packages = rows
            .into_iter()
            .map(|(signed, projects)| {
                let signed: SignedCrewPackage =
                    serde_json::from_str(&signed).map_err(|_| unreadable())?;
                Ok(StoredCrewPackage {
                    package: serde_json::from_str(&signed.manifest).map_err(|_| unreadable())?,
                    installed_project_ids: serde_json::from_str(&projects)
                        .map_err(|_| unreadable())?,
                    signed,
                })
            })
            .collect::<Result<Vec<_>, CoreError>>()?;
        packages.sort_by(|a, b| {
            (&a.package.slug, &a.package.publisher)
                .cmp(&(&b.package.slug, &b.package.publisher))
                .then_with(|| {
                    parse_version(&b.package.version).cmp(&parse_version(&a.package.version))
                })
        });
        Ok(packages)
    }

    /// Remembers which package a project's crew came from.
    pub fn record_crew_install(
        &self,
        project_id: &str,
        digest: &str,
        now_ms: u64,
    ) -> Result<(), CoreError> {
        self.with_conn(|conn| {
            db(
                conn.execute(
                    "INSERT INTO crew_installs (project_id, digest, installed_at_ms)
                     VALUES (?1, ?2, ?3)
                     ON CONFLICT(project_id, digest) DO UPDATE
                     SET installed_at_ms = excluded.installed_at_ms",
                    params![project_id, digest, now_ms as i64],
                ),
                "record crew install",
            )?;
            Ok(())
        })
    }

    pub fn latest_crew_install(&self, project_id: &str) -> Result<Option<String>, CoreError> {
        self.with_conn(|conn| {
            db(
                conn.query_row(
                    "SELECT digest FROM crew_installs WHERE project_id = ?1
                     ORDER BY installed_at_ms DESC, rowid DESC LIMIT 1",
                    params![project_id],
                    |row| row.get(0),
                )
                .optional(),
                "read crew install",
            )
        })
    }
}
