// SPDX-License-Identifier: GPL-3.0-or-later
use std::path::Path;
use std::time::Duration;

use switch_ui::mock::{
    ALIGN_BYTES, DemoScenario, GIB, GateRejection, HardmodStatus, MIB, Mode, RunOutcome, SwitchModel, WizardState,
    WizardStep, align_down, align_up, format_bytes, format_gib, snap_nearest,
};
use switch_ui::{
    WINDOW_DEFAULT_HEIGHT, WINDOW_DEFAULT_WIDTH, WINDOW_MAX_HEIGHT, WINDOW_MAX_WIDTH, WINDOW_MIN_HEIGHT,
    WINDOW_MIN_WIDTH, disk_confirm_token,
};

fn pass_hardware_gates(state: &mut WizardState) {
    assert_eq!(state.step, WizardStep::Model);
    state.select_model(SwitchModel::Oled);
    state.next_step();
    assert_eq!(state.step, WizardStep::Hardmod);
    state.select_hardmod(HardmodStatus::Yes);
    state.next_step();
    assert_eq!(state.step, WizardStep::Card);
}

#[test]
fn alignment_helpers_match_16_mib_boundary() {
    assert_eq!(align_down(64 * GIB + 7 * MIB, ALIGN_BYTES), 64 * GIB);
    assert_eq!(align_up(64 * GIB + 1, ALIGN_BYTES), 64 * GIB + 16 * MIB);
    assert_eq!(snap_nearest(64 * GIB + 7 * MIB, ALIGN_BYTES), 64 * GIB);
    assert_eq!(snap_nearest(64 * GIB + 8 * MIB, ALIGN_BYTES), 64 * GIB + 16 * MIB);
    assert_eq!(format_gib(64 * GIB), "64 GiB");
    assert_eq!(format_bytes(512 * MIB), "512.0 MiB");
}

#[test]
fn non_oled_models_reject_on_next_and_block_advancing() {
    for unsupported in [SwitchModel::V1, SwitchModel::V2, SwitchModel::Lite] {
        let mut state = WizardState::new(DemoScenario::Standard);
        assert_eq!(state.step, WizardStep::Model);
        assert!(!state.can_advance());

        state.select_model(unsupported);
        assert!(state.can_advance());
        state.next_step();

        assert_eq!(state.step, WizardStep::Model);
        assert_eq!(state.rejection, Some(GateRejection::UnsupportedModel(unsupported)));
        assert!(!state.can_advance());

        state.prev_step();
        assert_eq!(state.step, WizardStep::Model);
        assert_eq!(state.rejection, None);
    }

    let mut state = WizardState::new(DemoScenario::Standard);
    state.select_model(SwitchModel::Oled);
    state.next_step();
    assert_eq!(state.step, WizardStep::Hardmod);
    assert_eq!(state.rejection, None);
}

#[test]
fn unmodified_oled_rejects_on_next_and_hardmodded_continues() {
    let mut state = WizardState::new(DemoScenario::Standard);
    state.select_model(SwitchModel::Oled);
    state.next_step();
    assert_eq!(state.step, WizardStep::Hardmod);
    assert!(!state.can_advance());

    state.select_hardmod(HardmodStatus::No);
    assert!(state.can_advance());
    state.next_step();

    assert_eq!(state.step, WizardStep::Hardmod);
    assert_eq!(state.rejection, Some(GateRejection::NotHardmodded));
    assert!(!state.can_advance());

    state.dismiss_rejection();
    state.select_hardmod(HardmodStatus::Yes);
    state.next_step();
    assert_eq!(state.step, WizardStep::Card);
    assert_eq!(state.rejection, None);
}

#[test]
fn sd_card_without_hekate_rejects_on_next() {
    let mut state = WizardState::new(DemoScenario::Standard);
    pass_hardware_gates(&mut state);

    state.select_card("disk6");
    assert!(state.can_advance());
    state.next_step();

    assert_eq!(state.step, WizardStep::Card);
    assert_eq!(
        state.rejection,
        Some(GateRejection::HekateNotFound {
            card_name: "Lexar PLAY 512GB".to_owned(),
            card_id: "disk6".to_owned(),
            device_path: "/dev/disk6".to_owned(),
        })
    );
    assert!(!state.can_advance());

    state.prev_step();
    assert_eq!(state.rejection, None);
    state.select_card("disk4");
    state.next_step();
    assert_eq!(state.step, WizardStep::Setup);
}

#[test]
fn no_hekate_scenario_exposes_stock_card_and_blocks() {
    let mut state = WizardState::new(DemoScenario::NoHekate);
    pass_hardware_gates(&mut state);
    assert_eq!(state.selected_card_id.as_deref(), Some("disk4"));

    state.next_step();
    assert_eq!(state.step, WizardStep::Card);
    assert!(matches!(state.rejection, Some(GateRejection::HekateNotFound { .. })));
}

#[test]
fn mode_controls_visible_steps_and_card_usability() {
    let mut state = WizardState::new(DemoScenario::Standard);
    pass_hardware_gates(&mut state);
    assert_eq!(
        state.visible_steps(),
        vec![
            WizardStep::Model,
            WizardStep::Hardmod,
            WizardStep::Card,
            WizardStep::Setup,
            WizardStep::Size,
            WizardStep::Confirm,
            WizardStep::Progress,
        ]
    );

    state.next_step();
    assert_eq!(state.step, WizardStep::Setup);
    state.select_mode(Mode::Install);
    assert_eq!(
        state.visible_steps(),
        vec![
            WizardStep::Model,
            WizardStep::Hardmod,
            WizardStep::Card,
            WizardStep::Setup,
            WizardStep::Confirm,
            WizardStep::Progress,
        ]
    );

    assert!(state.cards[0].usable_for_mode(Mode::Install).is_ok());
    assert!(state.cards[1].usable_for_mode(Mode::Install).is_err());
    assert!(state.cards[2].usable_for_mode(Mode::PartitionAndInstall).is_err());
    assert!(state.cards[3].usable_for_mode(Mode::PartitionAndInstall).is_err());
}

#[test]
fn confirm_requires_exact_device_token_before_starting() {
    let mut state = WizardState::new(DemoScenario::Standard);
    pass_hardware_gates(&mut state);
    state.step = WizardStep::Confirm;
    assert!(!state.can_advance());

    state.confirm_text = "disk5".to_owned();
    assert!(!state.can_advance());

    state.confirm_text = "disk4".to_owned();
    assert!(state.can_advance());
    state.next_step();
    assert_eq!(state.step, WizardStep::Progress);
    assert!(state.run.is_some());
}

#[test]
fn simulated_run_completes_and_locks_cancel_on_write() {
    let mut state = WizardState::new(DemoScenario::Standard);
    pass_hardware_gates(&mut state);
    state.confirm_text = "disk4".to_owned();
    state.step = WizardStep::Confirm;
    state.next_step();

    let run = state.run.as_mut().expect("run started");
    assert!(!run.irreversible_entered);

    let mut steps = 0;
    while run.tick(Duration::from_millis(120), state.mode) {
        steps += 1;
        assert!(steps < 500, "simulated run did not terminate");
    }
    assert!(run.irreversible_entered);
    assert!(!run.cancel());
    assert!(matches!(run.outcome, RunOutcome::Done { ejected: true, .. }));
    let stage_ids: Vec<&str> = run.stages.iter().map(|s| s.id).collect();
    assert_eq!(
        stage_ids,
        vec![
            "prepare",
            "pretranslate",
            "seed",
            "assemble",
            "partition",
            "write_apfs",
            "write_boot"
        ]
    );
    assert!(run.logs.iter().any(|l| l.starts_with("$ switch-install ")));
    assert!(run.logs.iter().any(|l| l.starts_with("$ switch-seed ")));
    assert!(run.logs.iter().any(|l| l.starts_with("$ switch-assemble ")));
    assert!(run.logs.iter().any(|l| l.starts_with("$ switch-apfs ")));
    assert!(run.logs.iter().any(|l| l.starts_with("[ok] ")));
}

#[test]
fn window_size_bounds_are_ordered() {
    assert!(WINDOW_MIN_WIDTH < WINDOW_DEFAULT_WIDTH && WINDOW_DEFAULT_WIDTH < WINDOW_MAX_WIDTH);
    assert!(WINDOW_MIN_HEIGHT < WINDOW_DEFAULT_HEIGHT && WINDOW_DEFAULT_HEIGHT < WINDOW_MAX_HEIGHT);
}

#[test]
fn live_card_sync_adds_and_removes_cards_automatically() {
    let mut state = WizardState::new(DemoScenario::NoCards);
    pass_hardware_gates(&mut state);
    assert!(state.cards.is_empty());

    let mut live_card = switch_ui::mock::demo_cards(DemoScenario::NoHekate)
        .into_iter()
        .next()
        .expect("stock card");
    live_card.id = "disk9".to_owned();
    state.sync_live_cards(vec![live_card]);
    assert_eq!(state.cards.len(), 1);
    assert_eq!(state.selected_card_id.as_deref(), Some("disk9"));

    state.next_step();
    assert!(matches!(state.rejection, Some(GateRejection::HekateNotFound { .. })));

    state.sync_live_cards(Vec::new());
    assert!(state.cards.is_empty());
    assert_eq!(state.rejection, None);
    assert_eq!(state.selected_card_id, None);
}

#[test]
fn low_host_disk_space_blocks_setup_and_confirm() {
    let mut state = WizardState::new(DemoScenario::Standard);
    pass_hardware_gates(&mut state);
    state.next_step();
    assert_eq!(state.step, WizardStep::Setup);

    state.set_host_space("/tmp/switch-ios/cache".to_owned(), Some(10 * GIB));
    let shortfall = state
        .host_space_shortfall()
        .expect("24 GiB build needs more than 10 GiB");
    assert_eq!(shortfall.required_bytes, 24 * GIB);
    assert_eq!(shortfall.deficit_bytes(), 14 * GIB);
    assert!(!state.can_advance());

    state.set_host_space("/tmp/switch-ios/cache".to_owned(), Some(18 * GIB));
    assert!(!state.can_advance());
    state.selected_build_id = "21H461".to_owned();
    assert_eq!(state.host_space_shortfall(), None);
    assert!(state.can_advance());

    state.selected_build_id = "24B119".to_owned();
    assert!(!state.can_advance());
    state.select_mode(Mode::Partition);
    assert_eq!(state.host_space_shortfall(), None);
    assert!(state.can_advance());
}

#[test]
fn partition_segments_fill_entire_card() {
    for scenario in DemoScenario::ALL {
        for card in switch_ui::mock::demo_cards(scenario) {
            if let Some(c) = card.size_constraints {
                let seg = c.segments(c.default_size());
                let sum = seg.fat_kept_bytes
                    + seg.fat_relocated_bytes
                    + seg.fat_free_bytes
                    + seg.ios_new_bytes
                    + seg.other_bytes;
                assert_eq!(sum, seg.total_bytes, "card {}", card.id);
            }
        }
    }
}

#[test]
fn write_error_scenario_stops_with_resumable_failure() {
    let mut state = WizardState::new(DemoScenario::WriteError);
    pass_hardware_gates(&mut state);
    state.confirm_text = "disk4".to_owned();
    state.step = WizardStep::Confirm;
    state.next_step();

    let run = state.run.as_mut().expect("run started");
    while run.tick(Duration::from_millis(120), state.mode) {}
    assert!(matches!(run.outcome, RunOutcome::Failed { .. }));
}

#[test]
fn pending_journal_shortcuts_straight_to_confirm() {
    let mut state = WizardState::new(DemoScenario::PendingJournal);
    pass_hardware_gates(&mut state);
    state.choose_resume_journal("disk4");
    assert!(state.resume_journal);
    assert_eq!(state.step, WizardStep::Confirm);
    assert!(!state.visible_steps().contains(&WizardStep::Size));
    assert!(!state.visible_steps().contains(&WizardStep::Setup));
}

#[test]
fn confirm_token_normalizes_macos_linux_and_windows_device_paths() {
    assert_eq!(disk_confirm_token(Path::new("/dev/disk4")), "disk4");
    assert_eq!(disk_confirm_token(Path::new("/dev/sdb")), "sdb");
    assert_eq!(disk_confirm_token(Path::new("/dev/mmcblk0")), "mmcblk0");
    assert_eq!(disk_confirm_token(Path::new(r"\\.\PhysicalDrive2")), "PhysicalDrive2");
    assert_eq!(disk_confirm_token(Path::new(r"\\?\PhysicalDrive3")), "PhysicalDrive3");
}

#[test]
fn confirm_match_is_case_insensitive_and_trimmed() {
    let mut state = WizardState::new(DemoScenario::Standard);
    pass_hardware_gates(&mut state);
    state.step = WizardStep::Confirm;

    state.confirm_text = "  DISK4  ".to_owned();
    assert!(state.can_advance());

    let mut win_card = switch_ui::mock::demo_cards(DemoScenario::Standard)
        .into_iter()
        .next()
        .expect("card");
    win_card.device_path = r"\\.\PhysicalDrive2".to_owned();
    win_card.id = disk_confirm_token(Path::new(&win_card.device_path));
    assert_eq!(win_card.id, "PhysicalDrive2");
    assert!(win_card.matches_confirm("physicaldrive2"));
    assert!(win_card.matches_confirm("PhysicalDrive2"));
    assert!(!win_card.matches_confirm("PhysicalDrive3"));
}
