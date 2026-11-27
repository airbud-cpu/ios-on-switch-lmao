// SPDX-License-Identifier: GPL-3.0-or-later
use std::time::Duration;

use switch_ui::mock::{
    ALIGN_BYTES, DemoScenario, GIB, MIB, Mode, RunOutcome, WizardState, WizardStep, align_down, align_up, format_bytes,
    format_gib, snap_nearest,
};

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
fn mode_controls_visible_steps_and_card_usability() {
    let mut state = WizardState::new(DemoScenario::Standard);
    assert_eq!(
        state.visible_steps(),
        vec![
            WizardStep::Setup,
            WizardStep::Card,
            WizardStep::Size,
            WizardStep::Confirm,
            WizardStep::Progress,
        ]
    );

    state.select_mode(Mode::Install);
    assert_eq!(
        state.visible_steps(),
        vec![
            WizardStep::Setup,
            WizardStep::Card,
            WizardStep::Confirm,
            WizardStep::Progress,
        ]
    );
    // disk5 has no iOS slot so Install mode rejects it, while disk4 is usable.
    assert!(state.cards[0].usable_for_mode(Mode::Install).is_ok());
    assert!(state.cards[1].usable_for_mode(Mode::Install).is_err());
    assert!(state.cards[2].usable_for_mode(Mode::PartitionAndInstall).is_err());
}

#[test]
fn confirm_requires_exact_device_token_before_starting() {
    let mut state = WizardState::new(DemoScenario::Standard);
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
}

#[test]
fn write_error_scenario_stops_with_resumable_failure() {
    let mut state = WizardState::new(DemoScenario::WriteError);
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
    state.choose_resume_journal("disk4");
    assert!(state.resume_journal);
    assert_eq!(state.step, WizardStep::Confirm);
    assert!(!state.visible_steps().contains(&WizardStep::Size));
}
