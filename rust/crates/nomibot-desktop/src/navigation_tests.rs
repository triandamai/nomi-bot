use super::*;
use crate::organization::{OrganizationDialog, OrganizationTab};

#[test]
fn notices_clear_themselves_and_warnings_stay_longer() {
    let mut app = DesktopAppState::boot_for_test();
    app.toast_message = Some("Saved".into());
    app.status_banner = Some("Could not save".into());
    assert!(!app.clear_old_notices(1_000));
    assert!(!app.clear_old_notices(1_000 + TOAST_MS - 1));
    assert!(app.clear_old_notices(1_000 + TOAST_MS));
    assert!(app.toast_message.is_none() && app.status_banner.is_some());
    assert!(app.clear_old_notices(1_000 + WARNING_MS));
    assert!(app.status_banner.is_none());
}

#[test]
fn a_new_notice_gets_its_full_time() {
    let mut app = DesktopAppState::boot_for_test();
    app.toast_message = Some("First".into());
    app.clear_old_notices(0);
    app.toast_message = Some("Second".into());
    app.clear_old_notices(TOAST_MS - 1);
    app.clear_old_notices(TOAST_MS + 1);
    assert_eq!(app.toast_message.as_deref(), Some("Second"));
}

#[test]
fn escape_closes_one_layer_at_a_time_from_the_top() {
    let mut app = DesktopAppState::boot_for_test();
    app.open_organization(OrganizationTab::Overview);
    app.console_open = true;
    app.organization.dialog = Some(OrganizationDialog::NewProject);
    app.command_palette_open = true;

    assert!(app.close_top_layer());
    assert!(!app.command_palette_open && app.organization.dialog.is_some());
    assert!(app.close_top_layer());
    assert!(app.organization.dialog.is_none() && app.console_open);
    assert!(app.close_top_layer());
    assert!(!app.console_open);
    assert!(!app.close_top_layer());
}

#[test]
fn page_search_finds_pages_and_hides_demos_from_people() {
    assert_eq!(find_pages("organ", false)[0].page, NavPage::Organization);
    assert_eq!(find_pages(" SCOUT ", false)[0].page, NavPage::Scout);
    assert!(find_pages("zzz", true).is_empty());
    let demo = |p: &PageEntry| matches!(p.page, NavPage::ShowcaseSession | NavPage::DesignSystem);
    assert!(!find_pages("", false).iter().any(demo));
    assert!(find_pages("", true).iter().any(demo));
}

#[test]
fn enter_opens_the_first_page_found() {
    let mut app = DesktopAppState::boot_for_test();
    app.command_palette_open = true;
    app.command_query = "zzz".into();
    assert!(!app.open_first_found_page());
    assert!(app.command_palette_open);
    app.command_query = "organization".into();
    assert!(app.open_first_found_page());
    assert_eq!(app.active_page, NavPage::Organization);
    assert!(!app.command_palette_open);
}

#[test]
fn escape_leaves_the_name_screen_without_changing_the_name() {
    let mut app = DesktopAppState::boot_for_test();
    assert!(!app.close_top_layer(), "a name is needed first");
    assert!(app.profile.save("Sari", 1));
    app.profile.start_editing();
    assert!(!app.is_set_up());
    assert!(app.close_top_layer());
    assert!(app.profile.is_ready());
}
