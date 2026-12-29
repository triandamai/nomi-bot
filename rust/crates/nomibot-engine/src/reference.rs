//! An optional example organization built only from public commands anyone can use.

use crate::studio::{CrewTemplate, PlanBuilder, STUDIO_CREW};
use crate::NomiBotEngine;
use nomibot_core::*;
use nomibot_storage::now_ms;

/// Change the version when a template's text changes, so older installs stay identifiable.
pub(crate) const CATALOG: &str = "reference@1";

pub(crate) const PRODUCT_CREW: [CrewTemplate; 5] = [
    CrewTemplate { slug: "product-manager", name: "Product Manager", color: "#2563EB", soul: "You are a product manager. Turn goals into a small, ordered backlog. Give every item a user, a reason, and a testable outcome." },
    CrewTemplate { slug: "researcher", name: "Researcher", color: "#0D9488", soul: "You are a researcher. Separate what is known from what is assumed, name your sources, and end with the questions that still matter." },
    CrewTemplate { slug: "engineer", name: "Engineer", color: "#D97706", soul: "You are a software engineer. Choose the simplest design that works, state trade-offs, and say how each part will be tested." },
    CrewTemplate { slug: "qa-engineer", name: "QA Engineer", color: "#DC2626", soul: "You are a QA engineer. Look for missing cases, unclear requirements, and risky assumptions. Report each with steps to reproduce or a fix." },
    CrewTemplate { slug: "marketing-strategist", name: "Marketing Strategist", color: "#DB2777", soul: "You are a marketing strategist. Pick one audience and one message, then choose the few channels most likely to reach them." },
];

/// The engineer and the QA engineer.
pub(crate) const CODE_CREW: &[CrewTemplate] = PRODUCT_CREW.split_at(2).1.split_at(2).0;

const PRODUCT_BRIEF: &str = "A small app that helps freelancers send invoices and get paid on time. Replace this with your own product.";

const DEPARTMENTS: [(&str, &str, &[&str]); 4] = [
    (
        "Engineering",
        "Designs, builds, and tests the product.",
        &["engineer", "qa-engineer"],
    ),
    (
        "Product",
        "Decides what to build and why.",
        &["product-manager", "researcher"],
    ),
    (
        "Creative",
        "Makes presentations, images, and video.",
        &[
            "creative-director",
            "presentation-designer",
            "visual-designer",
            "video-producer",
            "scriptwriter",
        ],
    ),
    (
        "Marketing",
        "Brings the product to its audience.",
        &["marketing-strategist", "copywriter", "editor", "reviewer"],
    ),
];

impl NomiBotEngine {
    pub(crate) fn install_reference_organization(&self, name: &str) -> Result<String, CoreError> {
        let (organization, _, event) = self.storage.create_organization(name, now_ms())?;
        self.publish_event(event);
        if let Err(error) = self.fill_reference_organization(&organization.id) {
            // Leave nothing half-made behind.
            let _ = self.delete_organization(&organization.id, true);
            return Err(error);
        }
        Ok(organization.id)
    }

    fn fill_reference_organization(&self, organization_id: &str) -> Result<(), CoreError> {
        let mut departments = std::collections::HashMap::new();
        for (name, description, _) in DEPARTMENTS {
            let (department, event) =
                self.storage
                    .create_department(organization_id, name, description, now_ms())?;
            self.publish_event(event);
            departments.insert(name, department.id);
        }
        let build = self.example_project(
            organization_id,
            &departments["Product"],
            "Build a product",
            "From research to a reviewed specification and backlog.",
        )?;
        let launch = self.example_project(
            organization_id,
            &departments["Marketing"],
            "Launch a product",
            "A presentation, a campaign, and a short video.",
        )?;

        let crew = self.project_crew(&launch)?;
        for (name, _, roles) in DEPARTMENTS {
            for role in roles {
                let (_, event) = self.storage.add_department_agent(
                    &departments[name],
                    &crew[*role],
                    now_ms(),
                )?;
                self.publish_event(event);
            }
        }

        self.save_plan(&build, self.build_plan(&build)?)?;
        for (kind, title) in [
            (ArtifactKind::Presentation, "Launch presentation"),
            (ArtifactKind::Campaign, "Launch campaign"),
            (ArtifactKind::Video, "Launch video"),
        ] {
            let plan = self
                .plan_builder(&launch, title, PRODUCT_BRIEF)?
                .build(kind)?;
            self.save_plan(&launch, plan)?;
        }
        Ok(())
    }

    fn example_project(
        &self,
        organization_id: &str,
        department_id: &str,
        name: &str,
        description: &str,
    ) -> Result<String, CoreError> {
        let (project, event) = self.storage.create_project(
            organization_id,
            Some(department_id),
            name,
            description,
            now_ms(),
        )?;
        self.publish_event(event);
        let context = self.storage.get_project_context(&project.id)?;
        let (_, event) = self.storage.update_project_context(
            &project.id,
            context.revision,
            PRODUCT_BRIEF,
            now_ms(),
        )?;
        self.publish_event(event);
        self.install_crew(&project.id, CATALOG, &PRODUCT_CREW)?;
        self.install_crew(&project.id, "studio", &STUDIO_CREW)?;
        Ok(project.id)
    }

    pub(crate) fn save_plan(&self, project_id: &str, plan: TaskPlanDraft) -> Result<(), CoreError> {
        self.apply_task(
            uuid::Uuid::new_v4().to_string(),
            &Command::CreateTaskPlan {
                project_id: project_id.to_owned(),
                plan,
                start: false,
            },
        )
        .map(|_| ())
    }

    fn build_plan(&self, project_id: &str) -> Result<TaskPlanDraft, CoreError> {
        let mut plan: PlanBuilder<'_> =
            self.plan_builder(project_id, "Product specification", PRODUCT_BRIEF)?;
        let document = |title: &str| {
            PlanBuilder::file(
                ArtifactKind::Document,
                CapabilityId::DocumentCreate,
                title.into(),
            )
        };
        plan.step(
            "research",
            "researcher",
            "Research the problem",
            "Describe who has this problem, how they solve it today, and what is still unknown.",
            &[],
            None,
        )?;
        plan.step(
            "backlog",
            "product-manager",
            "Write the backlog",
            "Write an ordered backlog for the first release.",
            &["research"],
            Some(document("Backlog")),
        )?;
        plan.step("spec", "engineer", "Write the specification", "Write a technical specification for the first three backlog items, including how each will be tested.", &["backlog"], Some(document("Specification")))?;
        plan.step(
            "review",
            "qa-engineer",
            "Review the specification",
            "Review the specification against the backlog. List the changes to make.",
            &["backlog", "spec"],
            None,
        )?;
        let mut finished = document("Specification");
        finished.revises_step = Some("spec".into());
        finished.request_review = true;
        plan.step(
            "final",
            "engineer",
            "Finish the specification",
            "Apply the review and deliver the final specification.",
            &["spec", "review"],
            Some(finished),
        )?;
        Ok(plan.finish())
    }

    /// Deletes an organization and everything in it. With `remove_unused_crew`, also deletes
    /// template agents that no longer belong to any project or department.
    pub(crate) fn delete_organization(
        &self,
        organization_id: &str,
        remove_unused_crew: bool,
    ) -> Result<(), CoreError> {
        let events =
            self.storage
                .delete_organization(organization_id, remove_unused_crew, now_ms())?;
        for task_id in &events.running_task_ids {
            self.stop_task(task_id);
        }
        for event in events.events {
            self.publish_event(event);
        }
        Ok(())
    }
}
