use super::*;
#[test]
fn stale_preview_failure_preserves_newer_status_and_deadline() {
    let mut app = LabelApp::default();
    app.pending_key = Some(app.key());
    app.text.push_str("new");
    app.preview_due = Some(std::time::Instant::now());
    app.preview_status = "waiting".into();
    app.finish_preview_error("old".into());
    assert_eq!(app.preview_status, "waiting");
    assert!(app.pending_key.is_none() && app.preview_due.is_some());
    app.pending_key = Some(app.key());
    app.finish_preview_error("current".into());
    assert_eq!(app.preview_status, "current");
    assert!(app.preview_due.is_none());
}

#[test]
fn locked_layout_rejects_new_objects() {
    let mut app = LabelApp::default();
    app.layout.toggle_locked();
    app.add_feature(features::FeatureKind::Date);
    assert!(app.features.is_empty());
}

#[test]
fn tray_commands_respect_unsaved_work_and_pending_actions() {
    use tray_menu::Command;
    let mut app = LabelApp { text: "Work in progress".into(), ..Default::default() };
    let ctx = egui::Context::default();
    app.tray_action(Command::New, &ctx);
    assert!(matches!(app.pending_document_action, Some(PendingDocumentAction::New)));
    app.tray_action(Command::Convert, &ctx);
    assert!(!app.label_converter.open);
    app.pending_document_action = None;
    app.tray_action(Command::Recent("nonexistent-test-label.420p".into()), &ctx);
    assert!(app.file_status.contains("no longer available"));
    app.tray_action(Command::Convert, &ctx);
    assert!(app.label_converter.open);
    app.tray_action(Command::Settings, &ctx);
    assert!(app.show_preferences);
    app.tray_action(Command::About, &ctx);
    assert!(app.show_about);
    assert_eq!(app.text, "Work in progress");
}

#[test]
fn printer_status_updates_do_not_change_the_label_or_retain_stale_details() {
    let mut app = LabelApp { text: "Keep this label".into(), ..Default::default() };
    let document = app.document_key();
    let connected = sdk::DeviceStatus { connected: true, available: true, battery_percent: Some(75), charging: Some(true), tape_width_mm: Some(9), issues: vec![], print_block: None, message: None };
    app.apply_device_status(Ok(connected.clone()));
    assert_eq!(app.service_status, "Connected");
    assert!(app.device_status_time.is_some());
    for status in [sdk::DeviceStatus::unavailable(), sdk::DeviceStatus::disconnected()] {
        app.apply_device_status(Ok(status.clone()));
        assert_eq!(app.connected, Some(status.connected));
        assert_eq!(app.device_status.as_ref().unwrap().battery_percent, None);
        assert!(app.device_status_time.is_none());
        assert_eq!(app.document_key(), document);
    }
    app.apply_device_status(Ok(connected));
    app.apply_device_status(Err("Synthetic status failure".into()));
    assert_eq!(app.connected, None);
    assert!(app.device_status.is_none() && app.device_status_time.is_none());
    assert_eq!(app.document_key(), document);
}

#[test]
fn printer_details_render_in_compact_and_settings_views() {
    let mut app = LabelApp::default();
    for status in [
        sdk::DeviceStatus { connected: true, available: true, battery_percent: Some(75), charging: Some(true), tape_width_mm: Some(12), issues: vec!["Synthetic printer error".into()], print_block: None, message: None },
        sdk::DeviceStatus::unavailable(), sdk::DeviceStatus::disconnected(),
    ] {
        app.apply_device_status(Ok(status));
        egui::__run_test_ui(|ui| {
            ui.set_width(360.0);
            app.device_status_ui(ui, false);
            app.device_status_ui(ui, true);
        });
    }
}

#[test]
fn app_update_results_follow_the_current_repository_without_changing_the_label() {
    for current_repository in ["example/label-app", "example/other-app"] {
        let mut app = LabelApp { app_update_repository: current_repository.into(), text: "Keep this label".into(), ..Default::default() };
        app.next_status_check = std::time::Instant::now() + std::time::Duration::from_secs(60);
        let (send, receive) = std::sync::mpsc::channel();
        app.app_update_receiver = Some(receive);
        send.send(("example/label-app".into(), Ok(app_updates::Release { version: "1.0.0".into(), notes: "Synthetic notes".into(), url: "https://github.com/example/label-app/releases/tag/v1.0.0".into(), newer: true, package: None }))).unwrap();
        egui::__run_test_ui(|ui| { ui.set_width(1000.0); app.draw(ui); });
        assert_eq!(app.text, "Keep this label");
        assert_eq!(app.app_update_release.is_some(), current_repository == "example/label-app");
        assert!(app.app_update_receiver.is_none());
    }
}
fn finish_update_check(app: &mut LabelApp) {
    app.next_status_check = std::time::Instant::now() + std::time::Duration::from_secs(600);
    for _ in 0..100 {
        egui::__run_test_ui(|ui| { ui.set_width(1000.0); app.draw(ui); });
        if app.app_update_receiver.is_none() { return; }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("synthetic update worker did not finish");
}
fn synthetic_update(version: &str, newer: bool) -> app_updates::Release {
    app_updates::Release { version: version.into(), notes: "Synthetic release notes".into(), url: format!("https://github.com/example/label-app/releases/tag/v{version}"), newer, package: None }
}
#[test]
fn startup_checks_once_and_notifies_without_changing_work_or_a_verified_download() {
    let mut app = LabelApp { app_update_repository: "example/label-app".into(), text: "Keep this label".into(), ..Default::default() };
    app.app_update_prepared = Some(update_package::Prepared { version: "9.0.0".into(), install: std::path::PathBuf::from("synthetic"), files: Vec::new() });
    let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0)); let count = calls.clone();
    app.start_startup_update_check_with(move |repository| {
        assert_eq!(repository, "example/label-app"); count.fetch_add(1, std::sync::atomic::Ordering::Relaxed); Ok(synthetic_update("9.0.0", true))
    });
    assert!(app.app_update_receiver.is_some()); finish_update_check(&mut app);
    assert_eq!(app.app_update_notice_version(), Some("9.0.0")); assert_eq!(app.text, "Keep this label");
    assert_eq!(app.app_update_prepared.as_ref().unwrap().version, "9.0.0"); assert!(app.app_update_download.is_none()); assert!(!app.app_update_restarting);
    let count = calls.clone(); app.start_startup_update_check_with(move |_| { count.fetch_add(1, std::sync::atomic::Ordering::Relaxed); Ok(synthetic_update("9.0.0", true)) });
    assert!(app.app_update_receiver.is_none()); assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), 1);
}
#[test]
fn disabled_or_invalid_startup_update_settings_never_start_a_worker() {
    for repository in ["", "  ", "invalid repository"] {
        let mut app = LabelApp { app_update_repository: repository.into(), ..Default::default() };
        let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0)); let count = calls.clone();
        app.start_startup_update_check_with(move |_| { count.fetch_add(1, std::sync::atomic::Ordering::Relaxed); Err("should not run".into()) });
        assert!(app.app_update_receiver.is_none()); assert!(app.app_update_startup_checked); assert!(app.app_update_notice_version().is_none()); assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), 0);
    }
}
#[test]
fn up_to_date_and_offline_startup_checks_do_not_raise_update_notices() {
    for offline in [false, true] {
        let mut app = LabelApp { app_update_repository: "example/label-app".into(), text: "Keep this label".into(), ..Default::default() };
        app.start_startup_update_check_with(move |_| if offline { Err("Synthetic offline result".into()) } else { Ok(synthetic_update("0.1.0", false)) });
        finish_update_check(&mut app); assert!(app.app_update_notice_version().is_none()); assert_eq!(app.text, "Keep this label"); assert!(!app.show_preferences);
        if offline { assert!(app.app_update_status.contains("offline")); }
    }
}
#[test]
fn dismissing_an_update_is_per_version_and_does_not_disable_future_launch_notices() {
    let mut app = LabelApp { app_update_release: Some(synthetic_update("9.0.0", true)), ..Default::default() };
    assert_eq!(app.app_update_notice_version(), Some("9.0.0")); app.app_update_dismissed_version = Some("9.0.0".into()); assert!(app.app_update_notice_version().is_none());
    app.app_update_release = Some(synthetic_update("9.0.1", true)); assert_eq!(app.app_update_notice_version(), Some("9.0.1"));
    let reopened = LabelApp { app_update_release: Some(synthetic_update("9.0.0", true)), ..Default::default() }; assert_eq!(reopened.app_update_notice_version(), Some("9.0.0"));
}
#[test]
fn background_update_results_preserve_the_startup_recovery_message() {
    let mut app = LabelApp { app_update_repository: "example/label-app".into(), app_update_startup_message: Some("Synthetic interrupted update was recovered.".into()), ..Default::default() };
    app.start_startup_update_check_with(|_| Ok(synthetic_update("9.0.0", true))); finish_update_check(&mut app);
    assert_eq!(app.app_update_startup_message.as_deref(), Some("Synthetic interrupted update was recovered.")); assert!(app.app_update_status.contains("9.0.0"));
}
#[test]
fn viewing_a_notice_opens_update_details_without_downloading_or_closing() {
    let mut app = LabelApp { app_update_release: Some(synthetic_update("9.0.0", true)), ..Default::default() };
    app.view_app_update(); assert!(app.show_preferences); assert!(app.app_update_scroll_requested); assert!(app.app_update_notice_version().is_none());
    assert!(app.app_update_download.is_none()); assert!(!app.app_update_restarting); assert!(!app.allow_close);
}
#[test]
fn native_label_open_failure_preserves_current_work() {
    let mut app = LabelApp { text: "Keep current work".into(), ..Default::default() }; app.next_status_check = std::time::Instant::now() + std::time::Duration::from_secs(600);
    let (send, receive) = std::sync::mpsc::channel(); app.native_import_receiver = Some(receive); send.send(("synthetic.dymo".into(), Err("Synthetic unsupported document".into()))).unwrap();
    egui::__run_test_ui(|ui| { ui.set_width(1000.0); app.draw(ui); });
    assert_eq!(app.text, "Keep current work"); assert!(app.file_status.contains("unsupported")); assert!(app.native_template.is_none());
}
#[test]
fn conversion_blocks_exit_until_the_worker_finishes() {
    let mut app = LabelApp::default(); let (_send, receive) = std::sync::mpsc::channel(); app.conversion_receiver = Some(receive);
    app.perform_document_action(PendingDocumentAction::Exit, &egui::Context::default()); assert!(!app.allow_close); assert!(app.file_status.contains("conversion"));
}
#[test]
fn open_with_arguments_accept_native_and_project_paths_but_not_update_flags() {
    for value in ["label.dymo", "label.DYMO", "folder with spaces/label.420p", "label.label"] {
        assert!(startup_label_path([std::ffi::OsString::from(value)]).is_some());
    }
    for value in ["--apply-update", "--update-ready", "other.txt"] { assert!(startup_label_path([std::ffi::OsString::from(value)]).is_none()); }
}
#[test]
fn saving_a_project_cannot_overwrite_a_native_dymo_original() {
    let path = std::env::temp_dir().join(format!("420p-preserve-native-{}.dymo", std::process::id())); std::fs::write(&path, b"synthetic original").unwrap();
    let mut app = LabelApp::default(); assert!(app.save_as_from_dialog(&path).is_err()); assert_eq!(std::fs::read(&path).unwrap(), b"synthetic original"); std::fs::remove_file(path).unwrap();
}
fn finish_test_label_save(app: &mut LabelApp) {
    let result = app.export_receiver.as_ref().expect("DYMO save must run in the background").recv_timeout(std::time::Duration::from_secs(60)).unwrap();
    if let Err(error) = &result { panic!("DYMO save failed: {error}"); }
    app.finish_label_write(result, &egui::Context::default());
}
#[test]
fn save_formats_reject_unsupported_extensions_and_native_json_overwrite() {
    let path = std::env::temp_dir().join(format!("420p-save-format-{}.label", std::process::id()));
    std::fs::write(&path, b"synthetic native file").unwrap();
    let mut app = LabelApp::default();
    assert!(app.save_label_as_from_dialog(&path, false).unwrap_err().contains(".420p"));
    app.project_path = Some(path.with_extension("DYMO"));
    assert!(app.save_current().unwrap_err().contains("DYMO save"));
    assert_eq!(std::fs::read(&path).unwrap(), b"synthetic native file");
    std::fs::remove_file(path).unwrap();
}
#[test]
fn dymo_save_completion_preserves_newer_edits_and_failed_save_state() {
    let mut app = LabelApp { text: "Saved text".into(), ..Default::default() };
    let key = app.document_key(); app.text = "Newer edit".into();
    let path = std::path::PathBuf::from("synthetic.DYMO");
    app.pending_document_action = Some(PendingDocumentAction::Exit);
    app.finish_label_write(Ok(LabelWrite { path: path.clone(), bytes: b"synthetic XML".to_vec(), saved_key: Some(key.clone()), continue_pending: true, warning: None }), &egui::Context::default());
    assert_eq!(app.project_path.as_ref(), Some(&path)); assert_eq!(app.saved_key, key);
    assert_ne!(app.document_key(), app.saved_key); assert!(app.file_status.contains("Newer edits")); assert!(!app.allow_close);
    assert!(matches!(app.pending_document_action, Some(PendingDocumentAction::Exit)));
    app.finish_label_write(Err("Synthetic write failure".into()), &egui::Context::default());
    assert_eq!(app.project_path.as_ref(), Some(&path)); assert_eq!(app.saved_key, key); assert_eq!(app.text, "Newer edit"); assert!(!app.allow_close);
}
#[test]
fn dymo_save_completion_continues_only_after_success_and_export_keeps_destination() {
    let mut app = LabelApp { text: "Save then close".into(), project_path: Some("project.420p".into()), ..Default::default() };
    let saved_key = app.saved_key.clone(); let ctx = egui::Context::default();
    app.finish_label_write(Ok(LabelWrite { path: "copy.dymo".into(), bytes: vec![], saved_key: None, continue_pending: false, warning: None }), &ctx);
    assert_eq!(app.project_path.as_deref(), Some(std::path::Path::new("project.420p"))); assert_eq!(app.saved_key, saved_key);
    app.pending_document_action = Some(PendingDocumentAction::Exit);
    app.finish_label_write(Ok(LabelWrite { path: "saved.dymo".into(), bytes: b"synthetic XML".to_vec(), saved_key: Some(app.document_key()), continue_pending: true, warning: None }), &ctx);
    assert_eq!(app.saved_key, app.document_key()); assert!(app.allow_close); assert!(app.pending_document_action.is_none());
}
#[test]
fn active_dymo_save_blocks_document_switching_and_overlapping_saves() {
    let mut app = LabelApp { text: "Keep the saving document".into(), ..Default::default() };
    let (_send, receive) = std::sync::mpsc::channel(); app.export_receiver = Some(receive); let ctx = egui::Context::default();
    app.request_document_action(PendingDocumentAction::New, &ctx);
    app.perform_document_action(PendingDocumentAction::Open("another.420p".into()), &ctx);
    app.perform_document_action(PendingDocumentAction::Exit, &ctx);
    assert_eq!(app.text, "Keep the saving document"); assert!(!app.allow_close); assert!(app.pending_document_action.is_none());
    assert!(app.save_label_as_from_dialog(std::path::Path::new("another.420p"), false).is_err());
}
#[test]
fn dymo_save_as_and_ctrl_s_use_sdk_xml_without_a_printer_or_existing_preview_when_fixtures_supplied() {
    let (Ok(bridge), Ok(dir)) = (std::env::var("DYMO_TEST_BRIDGE"), std::env::var("DYMO_TEST_TEMPLATE_DIR")) else { return; };
    let stamp = format!("{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos());
    let path = std::env::temp_dir().join(format!("420p-native-save-{stamp}.DYMO"));
    let template = std::path::PathBuf::from(dir).join("9mm.dymo"); let original = std::fs::read(&template).unwrap();
    let mut app = LabelApp { text: "First & saved".into(), template_path: template.to_string_lossy().into_owned(), bold: true, ..Default::default() };
    assert!(app.preview_snapshot.is_none()); assert!(app.connected.is_none());
    assert_eq!(app.save_label_as_from_dialog(&path, false).unwrap(), SaveState::Pending); finish_test_label_save(&mut app);
    let first = std::fs::read(&path).unwrap(); assert!(String::from_utf8_lossy(&first).contains("<DesktopLabel"));
    assert_eq!(native_labels::read_with_bridge(&path, bridge.clone().into()).unwrap().text, app.text);
    assert_eq!(app.saved_key, app.document_key()); assert_eq!(app.project_path.as_ref(), Some(&path));
    // Simulate another programme creating a file while the lossy-save
    // decision is open. The picker had confirmed an unused filename.
    let conflict = path.with_extension("conflict.dymo");
    let confirmed = destination_contents(&conflict).unwrap();
    std::fs::write(&conflict, b"keep external changes").unwrap();
    app.start_dymo_write(conflict.clone(), confirmed, true, false).unwrap();
    let rejected = app.export_receiver.take().unwrap().recv_timeout(std::time::Duration::from_secs(60)).unwrap();
    assert!(rejected.is_err());
    assert_eq!(std::fs::read(&conflict).unwrap(), b"keep external changes");
    std::fs::remove_file(conflict).unwrap();
    let alias = path.with_extension("dymo");
    assert!(app.start_dymo_write(alias, Some(first.clone()), false, false).unwrap_err().contains("Use Save"));
    assert!(app.export_receiver.is_none());
    app.text = "Changed using Ctrl+S · Café £5".into();
    assert_eq!(app.save_label_current(false).unwrap(), SaveState::Pending); finish_test_label_save(&mut app);
    let second = std::fs::read(&path).unwrap(); assert_ne!(first, second);
    assert_eq!(native_labels::read_with_bridge(&path, bridge.into()).unwrap().text, app.text);
    let project = path.with_extension("420p");
    assert_eq!(app.save_label_as_from_dialog(&project, false).unwrap(), SaveState::Complete);
    let mut reopened = LabelApp::default(); reopened.load_project(&project).unwrap(); assert_eq!(reopened.text, app.text);
    app.project_path = Some(path.clone()); app.saved_disk_snapshot = Some(second);
    std::fs::write(&path, b"external edit").unwrap();
    assert!(app.save_label_current(false).unwrap_err().contains("changed outside")); assert!(app.export_receiver.is_none());
    assert_eq!(std::fs::read(&path).unwrap(), b"external edit"); assert_eq!(std::fs::read(template).unwrap(), original);
    std::fs::remove_file(path).unwrap(); std::fs::remove_file(project).unwrap();
}
#[test]
fn native_export_preserves_embedded_table_and_whitespace_only_rich_text_runs() {
    let (Ok(fixtures), Ok(_)) = (std::env::var("DYMO_TEST_TEMPLATE_DIR"), std::env::var("DYMO_TEST_BRIDGE")) else { return; };
    let dir = project_io::create_staging_dir(&std::env::temp_dir()).unwrap();
    let native = dir.join("source.dymo");
    let project = dir.join("converted.420p");
    let restored = dir.join("restored.dymo");
    let text = include_str!("../sdk-bridge/default-text.xml");
    let span = &text[text.find("<TextSpan>").unwrap()..text.find("</TextSpan>").unwrap() + "</TextSpan>".len()];
    let runs: String = ["A", "   ", "B"].iter().map(|value| span.replace("<Text />", &format!("<Text>{value}</Text>"))).collect();
    let source = std::fs::read_to_string(std::path::Path::new(&fixtures).join("9mm.dymo")).unwrap()
        .replace("<LabelObjects />", &format!("<LabelObjects>{}</LabelObjects>", text.replace(span, &runs)))
        .replace("<Columns></Columns>", "<Columns><Column>Sample</Column></Columns>")
        .replace("<Rows></Rows>", "<Rows><Row><Cell>  </Cell></Row><Row><Cell>A &amp; B</Cell></Row></Rows>");
    std::fs::write(&native, &source).unwrap();
    let original = native_labels::read(&native).unwrap();
    assert_eq!(original.text, "A   B");
    let expected_preview = sdk::native_preview(original).unwrap().image;
    convert_label_file(&native, &project, label_conversion::Direction::ToProject).unwrap();
    convert_label_file(&project, &restored, label_conversion::Direction::ToDymo).unwrap();
    let exported = std::fs::read_to_string(&restored).unwrap();
    assert!(exported.contains("<Column>Sample</Column>"));
    assert!(exported.contains("<Cell>  </Cell>"));
    assert!(exported.contains("<Cell>A &amp; B</Cell>"));
    let reopened = native_labels::read(&restored).unwrap();
    assert_eq!(reopened.text, "A   B");
    assert_eq!(sdk::native_preview(reopened).unwrap().image, expected_preview);
    assert_eq!(std::fs::read_to_string(&native).unwrap(), source);
    for path in [native, project, restored] { std::fs::remove_file(path).unwrap(); }
    std::fs::remove_dir(dir).unwrap();
}
#[test]
fn large_native_image_roundtrips_through_checked_save_and_project_conversion() {
    let (Ok(fixtures), Ok(_)) = (std::env::var("DYMO_TEST_TEMPLATE_DIR"), std::env::var("DYMO_TEST_BRIDGE")) else { return; };
    let dir = std::env::temp_dir().join(format!("420p-large-image-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    std::fs::create_dir(&dir).unwrap();
    let image = dir.join("synthetic.png");
    let mut state = 47_u32;
    let mut channel = || {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (state >> 24) as u8
    };
    image::RgbImage::from_fn(1050, 1050, |_, _| image::Rgb([channel(), channel(), channel()])).save(&image).unwrap();
    let native = dir.join("original.dymo");
    let project = dir.join("embedded.420p");
    let restored = dir.join("restored.dymo");
    let mut app = LabelApp { template_path: std::path::Path::new(&fixtures).join("9mm.dymo").to_string_lossy().into_owned(),
        black_and_white: false, image_path: image.to_string_lossy().into_owned(), ..Default::default() };
    assert_eq!(app.save_label_as_from_dialog(&native, false).unwrap(), SaveState::Pending);
    finish_test_label_save(&mut app);
    assert!(std::fs::metadata(&native).unwrap().len() > 4 * 1024 * 1024);
    let preview = sdk::native_preview(native_labels::read(&native).unwrap()).unwrap().image;
    convert_label_file(&native, &project, label_conversion::Direction::ToProject).unwrap();
    std::fs::remove_file(&image).unwrap();
    std::fs::remove_file(&native).unwrap();
    let mut embedded = LabelApp::default();
    embedded.load_project(&project).unwrap();
    assert_eq!(embedded.save_label_current(false).unwrap(), SaveState::Pending);
    embedded.text = "Edit while verifying".into();
    finish_test_label_save(&mut embedded);
    assert_ne!(embedded.document_key(), embedded.saved_key);
    assert!(embedded.file_status.contains("Newer edits"));
    convert_label_file(&project, &restored, label_conversion::Direction::ToDymo).unwrap();
    assert_eq!(sdk::native_preview(native_labels::read(&restored).unwrap()).unwrap().image, preview);
    std::fs::remove_file(project).unwrap();
    std::fs::remove_file(restored).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn conversion_refuses_to_recycle_a_counter_project_or_leave_an_unusable_destination() {
    use label_conversion::{Direction, Event, Request};
    let root = std::env::temp_dir().join(format!("420p-convert-counter-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    std::fs::create_dir(&root).unwrap();
    let output = root.join("output");
    std::fs::create_dir(&output).unwrap();
    let source = root.join("sequence.420p");
    let mut app = LabelApp::default();
    app.features.add(features::FeatureKind::Counter, 9).unwrap();
    app.save_as(&source).unwrap();
    let original = std::fs::read(&source).unwrap();
    let mut request = Request::folder(root.clone(), output.clone(), Direction::ToDymo, false);
    request.recycle_originals = true;
    let mut result = None;
    label_conversion::run(request, &std::sync::atomic::AtomicBool::new(false),
        |event| if let Event::Finished(summary) = event { result = Some(summary); }, convert_label_file);
    let result = result.unwrap();
    assert_eq!((result.converted, result.recycled, result.skipped), (0, 0, 1));
    assert!(result.details.iter().any(|e| e.contains("counter") && e.contains(".420p")));
    assert_eq!(std::fs::read(&source).unwrap(), original);
    assert_eq!(std::fs::read_dir(&output).unwrap().count(), 0);
    std::fs::remove_file(source).unwrap();
    std::fs::remove_dir(output).unwrap();
    std::fs::remove_dir(root).unwrap();
}

#[test]
fn directory_conversion_round_trips_both_formats_with_subfolders_and_sdk_preview_equality_when_fixtures_supplied() {
    use base64::Engine;
    use label_conversion::{Direction, Event, Request};
    let Ok(fixtures) = std::env::var("DYMO_TEST_TEMPLATE_DIR") else { return; };
    if std::env::var("DYMO_TEST_BRIDGE").is_err() { return; }
    let root = std::env::temp_dir().join(format!("420p-sdk-directory-conversion-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    std::fs::create_dir(&root).unwrap(); let root = std::fs::canonicalize(root).unwrap();
    let source = root.join("source"); let projects = root.join("projects"); let native_output = root.join("native-output");
    for folder in [&source, &projects, &native_output] { std::fs::create_dir(folder).unwrap(); }
    std::fs::create_dir(source.join("nested")).unwrap();
    let labels = [("one.with.dots.dymo", "9mm.dymo"), ("nested/two.dymo", "19mm.dymo")];
    let mut originals = Vec::new();
    for (relative, fixture) in labels {
        let bytes = std::fs::read(std::path::Path::new(&fixtures).join(fixture)).unwrap(); std::fs::write(source.join(relative), &bytes).unwrap(); originals.push((relative, bytes));
    }
    std::fs::write(source.join("invalid.dymo"), b"synthetic malformed document").unwrap();
    let cancel = std::sync::atomic::AtomicBool::new(false); let mut forward = None;
    label_conversion::run(Request::folder(source.clone(), projects.clone(), Direction::ToProject, true), &cancel,
        |event| if let Event::Finished(summary) = event { forward = Some(summary); }, convert_label_file);
    let forward = forward.unwrap(); assert_eq!(forward.converted, 2); assert_eq!(forward.skipped, 1); assert!(forward.details.iter().any(|error| error.contains("invalid.dymo")));
    let mut reverse = None;
    let cleanup = std::env::var("DYMO_TEST_RECYCLE").ok().as_deref() == Some("1");
    let mut reverse_request = Request::folder(projects.clone(), native_output.clone(), Direction::ToDymo, true);
    reverse_request.recycle_originals = cleanup; reverse_request.remove_empty_folders = cleanup;
    label_conversion::run(reverse_request, &cancel,
        |event| if let Event::Finished(summary) = event { reverse = Some(summary); }, convert_label_file);
    let reverse = reverse.unwrap(); assert_eq!(reverse.converted, 2); assert_eq!(reverse.skipped, 0);
    if cleanup { assert_eq!(reverse.recycled, 2); assert_eq!(reverse.folders_removed, 2); assert!(!projects.exists()); }
    for (relative, original) in originals {
        assert_eq!(std::fs::read(source.join(relative)).unwrap(), original);
        let before = native_labels::read(&source.join(relative)).unwrap(); let after = native_labels::read(&native_output.join(relative)).unwrap();
        let preview = |native: native_labels::NativeLabel| image::load_from_memory(&base64::engine::general_purpose::STANDARD.decode(native.reference_preview.unwrap()).unwrap()).unwrap().to_rgba8();
        assert_eq!(preview(before), preview(after)); assert_eq!(projects.join(std::path::Path::new(relative).with_extension("420p")).is_file(), !cleanup);
    }
    assert_eq!(std::fs::read(source.join("invalid.dymo")).unwrap(), b"synthetic malformed document");
    assert_eq!(root.parent().unwrap(), std::fs::canonicalize(std::env::temp_dir()).unwrap()); assert!(root.file_name().unwrap().to_string_lossy().starts_with("420p-sdk-directory-conversion-"));
    std::fs::remove_dir_all(root).unwrap();
}
#[test]
fn existing_native_files_round_trip_without_source_changes_when_private_fixtures_supplied() {
    use base64::Engine;
    let (Ok(folder), Ok(bridge)) = (std::env::var("DYMO_TEST_NATIVE_DIR"), std::env::var("DYMO_TEST_BRIDGE")) else { return; };
    let mut tested = 0;
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path(); if path.extension().and_then(|s| s.to_str()) != Some("dymo") { continue; }
        let before = std::fs::read(&path).unwrap(); let native = native_labels::read_with_bridge(&path, bridge.clone().into()).unwrap();
        let reference = base64::engine::general_purpose::STANDARD.decode(native.reference_preview.as_ref().unwrap()).unwrap();
        let reference = image::load_from_memory(&reference).unwrap().to_rgba8();
        let preview = sdk::native_preview(native.clone()).unwrap(); assert_eq!(reference, preview.image, "The imported native preview changed");
        let mut app = LabelApp::default(); app.apply_native_label(&path, native);
        let target = std::env::temp_dir().join(format!("420p-native-converted-{}-{tested}.420p", std::process::id())); app.save_as(&target).unwrap();
        assert!(app.save_as(&target).is_err(), "conversion must not overwrite an existing project");
        let mut reopened = LabelApp::default(); reopened.load_project(&target).unwrap(); let embedded = reopened.native_template.unwrap();
        let preview = sdk::native_preview(embedded).unwrap(); assert_eq!(reference, preview.image, "The converted project preview changed");
        let dymo_target = target.with_extension("dymo");
        assert_eq!(app.save_label_as_from_dialog(&dymo_target, false).unwrap(), SaveState::Pending); finish_test_label_save(&mut app);
        let resaved = native_labels::read_with_bridge(&dymo_target, bridge.clone().into()).unwrap();
        let preview = sdk::native_preview(resaved).unwrap(); assert_eq!(reference, preview.image, "Saving as DYMO changed the imported preview");
        std::fs::remove_file(dymo_target).unwrap();
        assert_eq!(before, std::fs::read(&path).unwrap(), "The original DYMO file changed"); std::fs::remove_file(target).unwrap(); tested += 1;
    }
    assert!(tested > 0, "supply at least one private native fixture");
    println!("Verified {tested} original DYMO labels and converted projects without changing the originals.");
}
#[test]
fn close_guard_runs_without_drawing_a_minimised_editor() {
    let check_close = |app: &mut LabelApp, minimised| {
        let ctx = egui::Context::default();
        let mut raw = egui::RawInput::default();
        let viewport = raw.viewports.entry(egui::ViewportId::ROOT).or_default();
        viewport.minimized = Some(minimised);
        viewport.events.push(egui::ViewportEvent::Close);
        let mut frame = eframe::Frame::_new_kittest();
        if minimised {
            let mut output = ctx.run_logic(&raw, |ctx| eframe::App::logic(app, ctx, &mut frame));
            return output.viewport_commands.remove(&egui::ViewportId::ROOT).unwrap_or_default();
        }
        let output = ctx.run_ui(raw, |ui| eframe::App::logic(app, ui.ctx(), &mut frame));
        output.viewport_output[&egui::ViewportId::ROOT].commands.clone()
    };
    for minimised in [true, false] {
        let mut app = LabelApp::default();
        assert!(!check_close(&mut app, minimised).contains(&egui::ViewportCommand::CancelClose));
        app.text = "Unsaved label".into();
        let commands = check_close(&mut app, minimised);
        assert!(commands.contains(&egui::ViewportCommand::CancelClose));
        assert!(commands.contains(&egui::ViewportCommand::Minimized(false)));
        assert!(matches!(app.pending_document_action, Some(PendingDocumentAction::Exit)));
        app.allow_close = true;
        assert!(!check_close(&mut app, minimised).contains(&egui::ViewportCommand::CancelClose));
    }
    let mut printing = LabelApp::default();
    let (_sender, receiver) = std::sync::mpsc::channel();
    printing.print_receiver = Some(receiver);
    assert!(check_close(&mut printing, true).contains(&egui::ViewportCommand::CancelClose));
    assert!(printing.print_status.contains("print job"));
}

#[test]
fn refreshing_the_same_label_invalidates_ready_and_in_flight_batch_rows() {
    let mut app = LabelApp::default();
    app.prepared_batch = vec!["Recipient".into()];
    app.preview_key = Some(app.key());
    app.batch_preview_key = Some(app.batch_key());
    let previous = app.batch_key();
    let (old_worker, receiver) = std::sync::mpsc::channel();
    app.batch_preview_receiver = Some(receiver);
    let before_refresh = app.document_key();
    app.start_preview(&egui::Context::default());
    assert_eq!(before_refresh, app.document_key());
    assert_ne!(previous, app.batch_key());
    assert!(app.batch_preview_key.is_none() && app.batch_preview_receiver.is_none());
    assert!(old_worker.send((previous, Err("old result".into()))).is_err());
}

#[test]
fn late_contact_edit_stops_update_after_asynchronous_save() {
    let mut app = LabelApp { pending_document_action: Some(PendingDocumentAction::InstallUpdate), ..Default::default() };
    let saved_key = Some(app.document_key());
    app.data_tools.simulate_draft();
    app.finish_label_write(Ok(LabelWrite { path: "synthetic.dymo".into(), bytes: vec![],
        saved_key, continue_pending: true, warning: None }), &egui::Context::default());
    assert!(app.data_tools.has_unsaved_contacts());
    assert!(matches!(app.pending_document_action, Some(PendingDocumentAction::InstallUpdate)));
    assert!(!app.app_update_restarting);
}

#[test]
fn warn_before_flattening_studio_settings() {
    let mut app = LabelApp::default();
    assert!(!app.loses_editing_settings());
    app.layout.toggle_locked();
    assert!(app.loses_editing_settings());
    app.layout.toggle_locked();
    app.guides.set_snapping(false);
    assert!(app.loses_editing_settings());
    app.guides.set_snapping(true);
    app.add_feature(features::FeatureKind::Date);
    assert!(app.loses_editing_settings());
}

#[test]
fn stale_removals_recover_and_unreadable_saves_preserve_the_previous_file() {
    let dir = project_io::create_staging_dir(&std::env::temp_dir()).unwrap();
    let path = dir.join("removals.420p");
    let mut app = LabelApp::default();
    app.layout.enable_manual(&serde_json::json!([{"Name":"TextObject0","Kind":"TextObject","Xmm":1.0,
        "Ymm":0.0,"WidthMm":8.0,"HeightMm":5.0,"Layer":0,"IsValid":true,"InCanvas":true}])).unwrap();
    app.add_feature(features::FeatureKind::Qr);
    let mut old: serde_json::Value = serde_json::from_slice(&app.project_bytes().unwrap()).unwrap();
    for count in [64, 65] {
        let obsolete: Vec<String> = (2..count+2).map(|id| format!("Extra{id}")).collect();
        old["pendingLayoutRemovals"] = serde_json::json!(obsolete);
        std::fs::write(&path, serde_json::to_vec(&old).unwrap()).unwrap();
        app.load_project(&path).unwrap();
        assert!(app.removed_objects.is_empty());
        app.removed_objects = obsolete;
        app.save_current().unwrap();
        app.load_project(&path).unwrap();
        assert!(app.removed_objects.is_empty());
    }
    let before = std::fs::read(&path).unwrap();
    app.text = "z".repeat(501);
    assert!(app.save_current().is_err());
    assert_eq!(std::fs::read(&path).unwrap(), before);
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn cached_keys_follow_edits_but_ignore_selection() {
    let mut app = LabelApp::default();
    let empty = app.key();
    app.add_feature(features::FeatureKind::Shape);
    app.add_feature(features::FeatureKind::Line);
    let populated = app.key();
    assert_ne!(empty, populated);
    app.features.select_by_name("Extra1");
    assert_eq!(populated, app.key());
    app.layout.toggle_locked();
    assert_ne!(populated, app.key());
    app.layout.toggle_locked();
    assert_eq!(populated, app.key());
    app.features.remove_by_name("Extra1");
    assert_ne!(populated, app.key());
}

#[test]
fn refreshing_an_unchanged_image_path_restarts_the_design_image_load() {
    let mut app = LabelApp { image_path: "synthetic-missing-image.png".into(), ..Default::default() };
    app.design_image_key = format!("{:?}", (&app.image_path, app.black_and_white, app.threshold));
    assert!(app.design_image_receiver.is_none());
    app.start_preview(&egui::Context::default());
    assert!(app.design_image_receiver.is_some());
}

#[test]
fn final_exit_guard_preserves_a_print_started_after_the_unsaved_prompt() {
    let mut app = LabelApp::default();
    let (_sender, receiver) = std::sync::mpsc::channel();
    app.print_receiver = Some(receiver);
    let ctx = egui::Context::default();
    app.perform_document_action(PendingDocumentAction::Exit, &ctx);
    assert!(!app.allow_close, "a late print job must block confirmed exit");
    assert!(app.print_status.contains("current print job"));
    app.print_receiver = None;
    app.perform_document_action(PendingDocumentAction::Exit, &ctx);
    assert!(app.allow_close);
}
#[test]
fn update_restart_preserves_unsaved_work_until_the_user_decides() {
    let mut app = LabelApp { text: "Unsaved label".into(), ..Default::default() };
    app.request_document_action(PendingDocumentAction::InstallUpdate, &egui::Context::default());
    assert!(matches!(app.pending_document_action, Some(PendingDocumentAction::InstallUpdate)));
    assert_eq!(app.text, "Unsaved label"); assert!(!app.allow_close); assert!(!app.app_update_restarting);
    app.pending_document_action = None;
    assert_eq!(app.text, "Unsaved label"); assert!(!app.allow_close);
}
#[test]
fn update_restart_rechecks_late_printer_work_before_starting_a_helper() {
    let mut app = LabelApp::default(); let ctx = egui::Context::default();
    let (_send, receive) = std::sync::mpsc::channel(); app.print_receiver = Some(receive);
    app.perform_document_action(PendingDocumentAction::InstallUpdate, &ctx);
    assert!(!app.allow_close); assert!(!app.app_update_restarting); assert!(app.app_update_install_receiver.is_none());
    app.print_receiver = None;
    let (_send, receive) = std::sync::mpsc::channel(); app.preview_receiver = Some(receive);
    app.perform_document_action(PendingDocumentAction::InstallUpdate, &ctx);
    assert!(!app.allow_close); assert!(!app.app_update_restarting); assert!(app.app_update_install_receiver.is_none());
}
#[test]
fn closing_cancels_a_download_and_waits_for_it_without_discarding_a_label() {
    let mut app = LabelApp { text: "Keep this work".into(), ..Default::default() };
    let (send, receive) = std::sync::mpsc::channel(); app.app_update_download = Some(receive);
    let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)); app.app_update_cancel = Some(cancel.clone());
    app.request_document_action(PendingDocumentAction::Exit, &egui::Context::default());
    assert!(cancel.load(std::sync::atomic::Ordering::Acquire)); assert!(!app.allow_close); assert!(app.pending_document_action.is_none());
    send.send(update_package::DownloadEvent::Finished(Err("Cancelled".into()))).unwrap();
    app.poll_app_update_download(&egui::Context::default());
    assert!(matches!(app.pending_document_action, Some(PendingDocumentAction::Exit))); assert_eq!(app.text, "Keep this work"); assert!(!app.allow_close);
}
#[test]
fn download_completion_keeps_the_ui_in_sync_with_the_committed_stage() {
    let mut app = LabelApp::default(); let (send, receive) = std::sync::mpsc::channel(); app.app_update_download = Some(receive);
    app.app_update_cancel = Some(std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true)));
    send.send(update_package::DownloadEvent::Finished(Ok(update_package::Prepared { version: "9.0.0".into(), install: std::path::PathBuf::from("synthetic"), files: Vec::new() }))).unwrap();
    app.poll_app_update_download(&egui::Context::default());
    assert_eq!(app.app_update_prepared.as_ref().unwrap().version, "9.0.0");
    let (send, receive) = std::sync::mpsc::channel(); app.app_update_download = Some(receive);
    send.send(update_package::DownloadEvent::Finished(Err("Update download cancelled.".into()))).unwrap();
    app.poll_app_update_download(&egui::Context::default());
    assert_eq!(app.app_update_prepared.unwrap().version, "9.0.0"); assert!(app.app_update_download.is_none());
}
#[test]
fn a_restart_helper_error_keeps_the_editor_open_and_the_label_intact() {
    let mut app = LabelApp { text: "Keep this label".into(), app_update_restarting: true, ..Default::default() };
    app.next_status_check = std::time::Instant::now() + std::time::Duration::from_secs(600);
    let (send, receive) = std::sync::mpsc::channel(); app.app_update_install_receiver = Some(receive);
    send.send(Err("Synthetic permission failure".into())).unwrap();
    egui::__run_test_ui(|ui| { ui.set_width(1000.0); app.draw(ui); });
    assert!(!app.allow_close); assert!(!app.app_update_restarting); assert_eq!(app.text, "Keep this label"); assert!(app.app_update_status.contains("Synthetic permission failure"));
}
#[test]
fn new_and_open_clear_batch_and_keep_embedded_sources_local() {
    use base64::Engine;
    let mut app = LabelApp::default();
    let native = native_labels::NativeLabel::from_value(&serde_json::json!({
        "xml":base64::engine::general_purpose::STANDARD.encode(b"<DesktopLabel><LabelObjects><ShapeObject><Name>eXtra1</Name></ShapeObject></LabelObjects></DesktopLabel>"),
        "text":"","width":9,"font":"Arial","bold":false,"italic":false,"underline":false,"align":"Center"
    })).unwrap();
    let source = std::env::temp_dir().join("synthetic-origin").join("artwork.dymo");
    app.apply_native_label(&source, native);
    app.features.add(features::FeatureKind::Shape, 9).unwrap();
    assert_eq!(app.features.names(), ["Extra2"]);
    let mut legacy: serde_json::Value = serde_json::from_slice(&app.project_bytes().unwrap()).unwrap();
    assert_eq!(legacy["template"], "artwork.dymo");
    legacy["template"] = serde_json::json!(source);
    legacy["objects"] = serde_json::json!([]); // Project written before native name reservations.
    let target = std::env::temp_dir().join(format!("studio-editor-reopen-{}.420p", std::process::id()));
    std::fs::write(&target, serde_json::to_vec(&legacy).unwrap()).unwrap();
    app.prepared_batch.push("Previous job".into());
    app.show_batch = true;
    let previous_generation = app.batch_key();
    app.perform_document_action(PendingDocumentAction::New, &egui::Context::default());
    assert!(app.native_template.is_none());
    assert_eq!(app.template_path, built_in_template(9).unwrap_or_default());
    assert!(app.prepared_batch.is_empty() && !app.show_batch && app.batch_preview_key.is_none());
    app.prepared_batch.push("Previous job".into());
    assert_ne!(app.batch_key(), previous_generation);
    app.load_project(&target).unwrap();
    assert!(app.prepared_batch.is_empty());
    assert_eq!(app.template_path, "artwork.dymo");
    app.features.add(features::FeatureKind::Shape, 9).unwrap();
    assert_eq!(app.features.names(), ["Extra2"]);
    std::fs::remove_file(target).unwrap();
}

#[test]
fn native_artwork_only_can_print_from_complete_sdk_fallback_when_fixtures_supplied() {
    let (Ok(dir), Ok(_)) = (std::env::var("DYMO_TEST_TEMPLATE_DIR"), std::env::var("DYMO_TEST_BRIDGE")) else { return; };
    let template = std::path::Path::new(&dir).join("9mm.dymo");
    let barcode = serde_json::json!({"kind":"barcode","name":"Extra1","value":"12345","xmm":0,"ymm":0,"widthMm":5,"heightMm":5});
    let preview = sdk::preview(sdk::LabelSource { template: template.to_string_lossy().into_owned(), ..Default::default() }, String::new(), vec![barcode]).unwrap();
    assert!(preview.design_image.is_none(), "barcodes require the complete standard image");
    let bytes = sdk::export_snapshot(&preview.snapshot, String::new(), preview.objects).unwrap();
    let path = std::env::temp_dir().join(format!("studio-artwork-fallback-{}.dymo", std::process::id()));
    std::fs::write(&path, bytes).unwrap();
    let mut app = LabelApp { next_status_check: std::time::Instant::now() + std::time::Duration::from_secs(600), ..Default::default() };
    app.connected = Some(true);
    for (file, has_ink) in [(&path, true), (&template, false)] {
        let native = native_labels::read(file).unwrap();
        app.apply_native_label(file, native.clone());
        app.design_mode = true;
        app.observed_key = app.key();
        let preview = sdk::native_preview(native).unwrap();
        let (send, receive) = std::sync::mpsc::channel();
        app.preview_receiver = Some(receive); app.pending_key = Some(app.key()); app.preview_due = None;
        send.send(Ok(PreviewAttempt { layout: None, preview: Ok(preview) })).unwrap();
        egui::__run_test_ui(|ui| { ui.set_width(1100.0); app.draw(ui); });
        assert!(app.uses_sdk_geometry());
        assert!(app.preview_image.is_some() && app.highres_design.is_none());
        assert_eq!(app.can_print(), has_ink);
    }
    app.native_template = None;
    app.features.add(features::FeatureKind::Barcode, 9).unwrap();
    assert!(app.uses_sdk_geometry(), "Studio objects also use the complete standard preview when the high-resolution SDK renderer is unavailable");
    app.preview_image = None;
    assert!(!app.uses_sdk_geometry(), "provisional edits can use the approximate design before a render completes");
    std::fs::remove_file(path).unwrap();
}

#[test]
fn full_editor_primary_drag_moves_shape_with_empty_text_and_nested_scroll_area() {
    let mut app = LabelApp { template_path: "synthetic.dymo".into(), design_mode: false, zoom: 1.0, ..Default::default() };
    app.next_status_check = std::time::Instant::now() + std::time::Duration::from_secs(600);
    app.features.add(features::FeatureKind::Shape, 9).unwrap();
    app.guides.set_snapping(false);
    app.preview_dimensions = Some((40.866664338111875, 9.03111057281494));
    app.printable_origin = Some((10.583333081007003, 0.9877777189016341));
    app.printable_dimensions = Some((19.699999690055847, 7.055555891990661));
    app.all_layouts = Some(preview::Geometry::new(serde_json::json!([
        {"Name":"TextObject0","Kind":"TextObject","Xmm":0,"Ymm":0,"WidthMm":12.7,"HeightMm":7.0555559,"Layer":0,"IsValid":true,"InCanvas":true},
        {"Name":"Extra1","Kind":"ShapeObject","Xmm":12.69999924,"Ymm":0,"WidthMm":6.99999969,"HeightMm":7.0555559,"Layer":1,"IsValid":true,"InCanvas":true}
    ]), Some("TextObject0")));
    app.preview_snapshot = Some(sdk::test_snapshot()); app.preview_objects = Some(vec![]);
    app.preview_key = Some(app.key()); app.observed_key = app.key();
    let ctx = egui::Context::default();
    let mut frame = |events| {
        let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1280.0, 960.0))), events, ..Default::default() };
        let _ = ctx.run_ui(raw, |ui| {
            if app.preview_image.is_none() { app.preview_image = Some(ui.ctx().load_texture("synthetic-preview", egui::ColorImage::filled([290, 64], Color32::YELLOW), egui::TextureOptions::NEAREST)); }
            app.draw(ui);
        });
        (app.layout.is_manual(), app.layout.selected_names(), app.document_key())
    };
    let (_, _, before_click) = frame(vec![]);
    let rect = ctx.data(|data| data.get_temp::<egui::Rect>(egui::Id::new("test-label-preview-rect"))).unwrap();
    let start = egui::pos2(rect.left() + rect.width() * (26.783333 / 40.866664) as f32, rect.center().y);
    let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    frame(vec![egui::Event::PointerMoved(start), button(start, true)]);
    let (manual, selection, after_click) = frame(vec![button(start, false)]);
    assert!(!manual);
    assert_eq!(selection, ["Extra1"]);
    assert_eq!(before_click, after_click, "inspection must not dirty the document");
    frame(vec![egui::Event::PointerMoved(start), button(start, true)]);
    let end = start - Vec2::new(25.0, 0.0);
    frame(vec![egui::Event::PointerMoved(end)]);
    frame(vec![button(end, false)]);
    drop(frame);
    assert!(app.layout.is_manual(), "full editor should receive the primary drag, not the scroll area");
    let saved = app.layout.save_value();
    let shape = saved["objects"].as_array().unwrap().iter().find(|item| item["name"] == "Extra1").unwrap();
    assert!(shape["x"].as_f64().unwrap() < 12.0, "shape did not move: {saved}");
    assert!(app.pending_move.is_some());
    assert!(!app.can_print(), "moving invalidates the print snapshot until rerendered");
}
#[test]
fn preview_context_targets_the_clicked_object_and_deletes_only_that_identity() {
    let mut app = LabelApp { text: "Keep this text".into(), image_path: "image.png".into(), design_mode: false, ..Default::default() };
    app.features.add(features::FeatureKind::Shape, 9).unwrap();
    app.preview_dimensions = Some((40.0, 9.0));
    app.printable_dimensions = Some((40.0, 9.0));
    app.printable_origin = Some((0.0, 0.0));
    app.all_layouts = Some(preview::Geometry::new(serde_json::json!([
        {"Name":"TextObject0","Kind":"TextObject","Xmm":0,"Ymm":0,"WidthMm":8,"HeightMm":7,"Layer":0},
        {"Name":"Extra1","Kind":"ShapeObject","Xmm":10,"Ymm":0,"WidthMm":8,"HeightMm":7,"Layer":1},
        {"Name":"ImageObject0","Kind":"ImageObject","Xmm":20,"Ymm":0,"WidthMm":8,"HeightMm":7,"Layer":2}
    ]), None));
    app.preview_key = Some(app.key());
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(400.0, 90.0));
    assert_eq!(app.preview_target_at(egui::pos2(30.0, 30.0), rect), Some(PreviewContextTarget::PrimaryText("TextObject0".into())));
    let shape = app.preview_target_at(egui::pos2(130.0, 30.0), rect).unwrap();
    assert_eq!(shape, PreviewContextTarget::Feature("Extra1".into()));
    let image = app.preview_target_at(egui::pos2(230.0, 30.0), rect).unwrap();
    assert_eq!(image, PreviewContextTarget::Image("ImageObject0".into()));
    app.delete_preview_target(&shape);
    assert!(app.features.is_empty());
    assert_eq!(app.text, "Keep this text");
    assert_eq!(app.image_path, "image.png");
    assert!(app.preview_target_at(egui::pos2(230.0, 30.0), rect).is_none(), "stale geometry must not select an object");
    app.layout.set_locked(true);
    app.delete_preview_target(&image);
    assert_eq!(app.image_path, "image.png");
    app.layout.set_locked(false);
    app.delete_preview_target(&image);
    assert!(app.image_path.is_empty());
    assert_eq!(app.text, "Keep this text");
}
#[test]
fn workspace_fits_minimum_window_and_centres_short_and_extra_long_labels() {
    for (theme, width, height) in [
        (appearance::Appearance::Light, 720.0, 560.0),
        (appearance::Appearance::Dark, 1060.0, 760.0),
        (appearance::Appearance::Firefly, 1200.0, 800.0),
    ] {
        let ctx = egui::Context::default();
        theme.apply(&ctx);
        let mut app = LabelApp {
            next_status_check: std::time::Instant::now() + std::time::Duration::from_secs(600),
            service_status: "Disconnected".into(), connected: Some(false),
            preview_dimensions: Some((40.0, 9.0)), zoom: 1.0, ..Default::default()
        };
        app.observed_key = app.key();
        app.preview_key = Some(app.key());
        for (pixels, rulers, fit) in [(169, true, false), (3200, true, true), (3200, false, true)] {
            app.show_rulers = rulers;
            app.fit_requested = fit;
            app.preview_image = Some(ctx.load_texture("test-tape", egui::ColorImage::filled([pixels, 38], Color32::YELLOW), egui::TextureOptions::NEAREST));
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(width, height));
            for _ in 0..2 {
                let mut output = ctx.run_ui(egui::RawInput { screen_rect: Some(screen), ..Default::default() }, |ui| app.draw(ui));
                output.textures_delta.clear();
            }
            let rect = |name| ctx.data(|d| d.get_temp::<egui::Rect>(egui::Id::new(name))).unwrap();
            let canvas = rect("test-workspace-rect");
            let label = rect("test-label-preview-rect");
            let print = rect("test-print-rect");
            assert!(screen.contains_rect(canvas) && screen.contains_rect(print), "{theme:?}: screen {screen:?}, canvas {canvas:?}, print {print:?}");
            let ruler = if rulers { 36.0 } else { 0.0 };
            assert!((label.center().x - ruler / 2.0 - canvas.center().x).abs() < 1.0);
            if fit {
                assert!((label.width() + ruler - canvas.width()).abs() < 1.0);
                let fitted = app.zoom;
                app.toolbar_action(toolbar::Action::ZoomOut, &ctx);
                assert!(app.zoom <= fitted);
                app.toolbar_action(toolbar::Action::ZoomIn, &ctx);
                assert_eq!(app.zoom, 1.0);
            }
        }
    }
}

#[test]
fn editor_renders_with_object_tools_and_an_added_shape() {
    let mut app = LabelApp { next_status_check: std::time::Instant::now() + std::time::Duration::from_secs(60), ..Default::default() };
    app.features.add(features::FeatureKind::Shape, 9).unwrap();
    app.design_mode = false;
    egui::__run_test_ui(|ui| { ui.set_width(1000.0); app.draw(ui); });
    assert!(!app.features.is_empty());
}
#[test]
fn move_keeps_old_preview_visible_but_invalidates_print_snapshot() {
    let mut app = LabelApp { next_status_check: std::time::Instant::now() + std::time::Duration::from_secs(60), ..Default::default() };
    app.preview_snapshot = Some(sdk::test_snapshot());
    app.preview_objects = Some(vec![]);
    app.preview_key = Some("old key".into());
    app.observed_key = "old key".into();
    app.pending_move = Some(canvas_layout::MoveVisual { object: canvas_layout::Object { name: "shape".into(), x: 1.0, y: 0.0, width: 2.0, height: 2.0, layer: 0 }, x: 2.0, y: 0.0 });
    egui::__run_test_ui(|ui| {
        app.preview_image = Some(ui.ctx().load_texture("test-old-preview", egui::ColorImage::filled([8, 8], Color32::YELLOW), egui::TextureOptions::NEAREST));
        app.draw(ui);
    });
    assert!(app.preview_image.is_some(), "the old preview must remain visible while the SDK renders");
    assert!(app.preview_key.is_none() && app.preview_snapshot.is_none(), "a stale preview must never be printed");
}
#[test]
fn threshold_change_keeps_previous_image_visible_but_not_printable() {
    let mut app = LabelApp { template_path: "example.dymo".into(), image_path: "example.png".into(), connected: Some(true), ..Default::default() };
    app.next_status_check = std::time::Instant::now() + std::time::Duration::from_secs(60);
    app.preview_snapshot = Some(sdk::test_snapshot());
    app.preview_objects = Some(vec![]);
    app.preview_key = Some(app.key());
    app.observed_key = app.key();
    app.preview_base_key = Some(app.threshold_base_key());
    app.threshold = 200;
    egui::__run_test_ui(|ui| {
        app.preview_image = Some(ui.ctx().load_texture("threshold-old-preview", egui::ColorImage::filled([8, 8], Color32::YELLOW), egui::TextureOptions::NEAREST));
        app.draw(ui);
    });
    assert!(app.preview_image.is_some());
    assert!(app.preview_status.contains("Previous preview"), "{}", app.preview_status);
    assert!(!app.can_print());
    assert!(app.preview_snapshot.is_none());
}
#[test]
fn formatting_dropdowns_share_the_same_vertical_bounds() {
    egui::__run_test_ui(|ui| {
        ui.set_width(700.0);
        let (mut bold, mut italic, mut underline) = (false, false, false);
        let mut font = "Segoe UI".to_string();
        let mut align = "Center".to_string();
        let fonts = vec![font.clone()];
        let (first, second) = formatting_controls(ui, &mut bold, &mut italic, &mut underline, &mut font, &fonts, &mut align);
        assert!((first.top() - second.top()).abs() < 0.01, "formatting controls must have the same top edge");
        assert!((first.bottom() - second.bottom()).abs() < 0.01, "formatting controls must have the same bottom edge");
    });
}
#[test]
fn print_readiness_uses_final_ink_and_confirmed_printer_faults() {
    let mut app = LabelApp { connected: Some(true), image_path: "synthetic.png".into(), ..Default::default() };
    app.preview_key = Some(app.key());
    app.preview_snapshot = Some(sdk::test_snapshot());
    app.preview_objects = Some(vec![]);
    let ctx = egui::Context::default();
    app.preview_image = Some(ctx.load_texture("blank", egui::ColorImage::filled([1, 1], Color32::WHITE), egui::TextureOptions::NEAREST));
    assert!(!app.can_print());
    app.preview_has_ink = true;
    assert!(app.can_print());
    let (_sender, receiver) = std::sync::mpsc::channel();
    app.native_import_receiver = Some(receiver);
    assert!(!app.can_print());
    app.native_import_receiver = None;
    assert!(app.can_print());
    for fault in [sdk::PrintBlock::NoCassette, sdk::PrintBlock::LowPower, sdk::PrintBlock::PrinterError] {
        let mut status = sdk::DeviceStatus::unavailable();
        status.available = true;
        status.print_block = Some(fault);
        app.apply_device_status(Ok(status));
        assert!(!app.can_print());
    }
    app.apply_device_status(Ok(sdk::DeviceStatus::unavailable()));
    assert!(app.can_print());
    app.preview_print_issue = Some("Unreadable QR".into());
    assert!(!app.can_print());
}

#[test]
fn added_objects_require_dymo_preview_and_counters_are_planned() {
    let mut app = LabelApp { connected: Some(true), ..Default::default() };
    app.features.add(features::FeatureKind::Shape, 9).unwrap();
    app.preview_key = Some(app.key());
    app.preview_snapshot = Some(sdk::test_snapshot());
    app.preview_objects = Some(vec![]);
    assert!(!app.can_print(), "the smooth design does not show SDK objects");
    app.design_mode = false;
    assert!(app.can_print());
    app.features.add(features::FeatureKind::Counter, 9).unwrap();
    app.preview_key = Some(app.key());
    app.preview_objects = Some(app.features.request_value(9).unwrap().as_array().unwrap().clone());
    app.copies = 2;
    assert!(app.can_print());
    let objects = app.features.request_value(9).unwrap().as_array().unwrap().clone();
    assert_eq!(sequence::plan(&objects, app.copies).unwrap().labels.len(), 2);
    app.copies = 1;
    assert!(app.can_print());
}
#[test]
fn prepared_rows_reuse_the_captured_preview_objects() {
    let mut app = LabelApp { connected: Some(true), text: "Item".into(), ..Default::default() };
    app.features.add(features::FeatureKind::Date, 9).unwrap();
    assert!(app.features.request_value(9).is_err(), "captured values must not be generated at print time");
    let objects = app.features.capture_request(9).unwrap().as_array().unwrap().clone();
    app.preview_snapshot = Some(sdk::test_snapshot());
    app.preview_objects = Some(objects.clone());
    app.preview_key = Some(app.key());
    app.design_mode = false;
    app.prepared_batch = vec!["one".into(), "two".into()];
    assert!(app.can_print());
    let jobs = app.prepared_batch_jobs().unwrap();
    assert_eq!(jobs.len(), 2);
    assert_eq!(jobs[0].objects, objects);
    assert_eq!(jobs[1].objects, objects);
}
#[test]
fn context_edits_handle_unicode_selection_and_character_limit() {
    let mut text = "A£猫B".to_owned();
    assert_eq!(text_range(&text, 1..3), "£猫");
    assert_eq!(replace_text_range(&mut text, 1..3, "é"), 2);
    assert_eq!(text, "AéB");
    let mut text = "x".repeat(499);
    assert_eq!(replace_text_range(&mut text, 499..499, "猫🐈"), 500);
    assert_eq!(text.chars().count(), 500);
    assert!(text.ends_with('猫'));
}
#[test]
fn saved_label_round_trips_and_refuses_overwrite() {
    let path = std::env::temp_dir().join(format!("dymo420p-test-{}-{}.420p", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    let feature_data = serde_json::json!([{"kind":"qr", "value":"test content"}]);
    let features = features::Features::load_value(&feature_data, 19).unwrap();
    let mut original = LabelApp { text: "A & B".into(), width_mm: 19, template_path: "template.dymo".into(), bold: true, features, ..Default::default() };
    original.save_as(&path).unwrap();
    assert!(original.save_as(&path).is_err());
    let mut loaded = LabelApp::default();
    loaded.load_project(&path).unwrap();
    assert_eq!(loaded.text, "A & B"); assert_eq!(loaded.width_mm, 19); assert!(loaded.bold);
    assert_eq!(loaded.features.save_value(), original.features.save_value());
    std::fs::remove_file(path).unwrap();
}
#[test]
fn confirmed_save_as_replaces_only_the_expected_file() {
    let path = std::env::temp_dir().join(format!("dymo420p-save-as-{}-{}.420p", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    let mut app = LabelApp { text: "Initial".into(), ..Default::default() };
    app.save_as(&path).unwrap();
    let original = std::fs::read(&path).unwrap();
    app.text = "Replacement".into();
    app.save_as_expected(&path, Some(original)).unwrap();
    let saved = std::fs::read(&path).unwrap();
    assert!(String::from_utf8_lossy(&saved).contains("Replacement"));
    assert_eq!(app.saved_disk_snapshot.as_ref(), Some(&saved));
    assert_eq!(app.project_path.as_deref(), Some(path.as_path()));
    assert_eq!(app.saved_key, app.document_key());

    std::fs::write(&path, "external change").unwrap();
    app.text = "Must not replace external change".into();
    assert!(app.save_as_expected(&path, Some(saved.clone())).unwrap_err().contains("changed while preparing"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "external change");
    assert_eq!(app.saved_disk_snapshot.as_ref(), Some(&saved));
    assert_ne!(app.saved_key, app.document_key());
    std::fs::remove_file(path).unwrap();
}
#[test]
fn guides_and_manual_object_identities_survive_project_save_and_reopen() {
    let path = std::env::temp_dir().join(format!("dymo-layout-project-{}-{}.420p", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    let mut app = LabelApp { features: features::Features::load_value(&serde_json::json!([{"kind":"shape","name":"Extra2","variant":"Rectangle","value":""}]), 9).unwrap(), ..Default::default() };
    let snapshot = serde_json::json!([
        {"Name":"TextObject0","Kind":"TextObject","Xmm":1.0,"Ymm":0.0,"WidthMm":8.0,"HeightMm":5.0,"Layer":0,"IsValid":true,"InCanvas":true},
        {"Name":"Extra2","Kind":"ShapeObject","Xmm":12.0,"Ymm":0.0,"WidthMm":5.0,"HeightMm":5.0,"Layer":1,"IsValid":true,"InCanvas":true},
        {"Name":"ImageObject0","Kind":"ImageObject","Xmm":18.0,"Ymm":0.0,"WidthMm":5.0,"HeightMm":5.0,"Layer":2,"IsValid":true,"InCanvas":true}
    ]);
    app.layout.enable_manual(&snapshot).unwrap();
    app.guides = guides::Guides::load_value(&serde_json::json!({"version":1,"visible":true,"snap":true,"verticalMm":[10.0],"horizontalMm":[2.0]})).unwrap();
    app.removed_objects.push("ImageObject0".into());
    app.save_as(&path).unwrap();
    let mut reopened = LabelApp::default(); reopened.load_project(&path).unwrap();
    assert_eq!(reopened.features.names(), vec!["Extra2"]);
    assert_eq!(reopened.layout.save_value(), app.layout.save_value());
    assert_eq!(reopened.guides.save_value(), app.guides.save_value());
    assert_eq!(reopened.removed_objects, vec!["ImageObject0"]);
    std::fs::remove_file(path).unwrap();
}
#[test]
fn save_detects_external_changes_before_replacing_a_label() {
    let path = std::env::temp_dir().join(format!("dymo420p-conflict-{}-{}.420p", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    let mut app = LabelApp { text: "Initial".into(), ..Default::default() };
    app.save_as(&path).unwrap();
    app.text = "Edited in app".into();
    app.save_current().unwrap();
    assert!(std::fs::read_to_string(&path).unwrap().contains("Edited in app"));
    std::fs::write(&path, "external update").unwrap();
    app.text = "Another change".into();
    assert!(app.save_current().unwrap_err().contains("changed outside"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "external update");
    std::fs::remove_file(path).unwrap();
}

#[test]
fn row_preview_preserves_counter_offset_and_checks_the_entire_batch() {
    let mut app = LabelApp::default();
    app.features.add(features::FeatureKind::Counter, 9).unwrap();
    app.preview_objects = Some(vec![serde_json::json!({"kind":"counter","startAt":12,"increment":2})]);
    app.prepared_batch = (0..100).map(|index| index.to_string()).collect();
    let jobs = app.batch_jobs_for(97..98).unwrap();
    assert_eq!(jobs.len(), 1);
    assert_eq!(jobs[0].objects[0]["startAt"], 206);
    assert_eq!(jobs[0].text, "97");
    assert_eq!(jobs[0].objects, app.prepared_batch_jobs().unwrap()[97].objects);
    app.prepared_batch[99] = "x".repeat(501);
    assert!(app.batch_jobs_for(0..1).is_err());
    app.prepared_batch[99].clear();
    app.preview_objects.as_mut().unwrap()[0]["startAt"] = serde_json::json!(999999998);
    assert!(app.batch_jobs_for(0..1).is_err());
}

#[test]
fn pending_import_prevents_switches_and_batch_submission() {
    let mut app = LabelApp { text: "current".into(), connected: Some(true), ..Default::default() };
    app.preview_key = Some(app.key());
    app.batch_preview_key = Some(app.batch_key());
    assert!(app.batch_ready());
    let (_send, receive) = std::sync::mpsc::channel();
    app.native_import_receiver = Some(receive);
    let ctx = egui::Context::default();
    app.request_document_action(PendingDocumentAction::New, &ctx);
    app.perform_document_action(PendingDocumentAction::New, &ctx);
    assert_eq!(app.text, "current");
    assert!(app.pending_document_action.is_none());
    assert!(!app.batch_ready());
}

#[test]
fn completed_batch_reports_outcome_only_to_the_submitted_selection() {
    for changed in [false, true] {
        let mut app = LabelApp::default();
        app.prepared_batch = vec!["one".into(), "two".into()];
        app.printing_batch_key = Some(app.batch_key());
        app.batch_status = "waiting".into();
        if changed { app.batch_selected = 1; }
        let (send, receive) = std::sync::mpsc::channel();
        app.print_receiver = Some(receive);
        send.send(PrintEvent::BatchDone(batch::Outcome::Completed { accepted: 2 })).unwrap();
        app.poll_print(&egui::Context::default());
        assert!(app.print_receiver.is_none());
        assert_eq!(app.batch_status == "waiting", changed);
        assert!(app.print_status.contains("2 label jobs"));
    }
}

#[test]
fn obsolete_worker_disconnect_cannot_replace_a_new_document_status() {
    let mut app = LabelApp::default();
    let (send, receive) = std::sync::mpsc::channel();
    app.preview_receiver = Some(receive);
    app.pending_key = Some(app.key());
    app.text.push_str("replacement");
    app.preview_status = "new document".into();
    drop(send);
    app.poll_preview(&egui::Context::default());
    assert!(app.pending_key.is_none() && app.preview_receiver.is_none());
    assert_eq!(app.preview_status, "new document");
}

#[test]
fn geometry_keeps_blank_text_editable_but_out_of_hit_testing() {
    let geometry = preview::Geometry::new(serde_json::json!([
        {"Name":"TextObject0","Kind":"TextObject","Xmm":0,"Ymm":0,"WidthMm":8,"HeightMm":7,"Layer":0},
        {"Name":"Extra1","Kind":"ShapeObject","Xmm":10,"Ymm":0,"WidthMm":8,"HeightMm":7,"Layer":1}
    ]), Some("textobject0"));
    assert_eq!(geometry.snapshot.as_array().unwrap().len(), 2);
    let visible = geometry.visible.unwrap();
    assert_eq!(visible.len(), 1);
    assert_eq!(visible[0].name, "Extra1");
}
