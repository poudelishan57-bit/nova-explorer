//! Phase 4: advanced tabs (pin/close), grid & details views, preview panel, dual-pane.

use nova_explorer::app::state::{AppState, ViewMode};
use nova_explorer::preview::PreviewContent;
use nova_explorer::ui::tabstrip::{tab_index_at, tab_width};

fn app() -> AppState {
    AppState::new("/tmp".to_string())
}

#[test]
fn test_phase4_defaults() {
    let state = app();
    assert_eq!(state.view_mode(), ViewMode::Details, "details view is the default");
    assert_eq!(state.panes(), 1, "single pane by default");
    assert!(!state.is_split());
    assert_eq!(state.active_pane(), 0);
    assert!(!state.preview_open(), "preview starts closed");
    assert!(!state.preview_loading());
    assert!(matches!(state.preview_content(), PreviewContent::None));
    assert!(state.preview_target().is_none());
}

#[test]
fn test_pin_moves_tab_to_front_group() {
    let mut state = app();
    let first_id = state.active_pane_tabs()[0].id;
    state.add_tab();
    let second_id = state.active_pane_tabs()[1].id;

    // Pin the last tab: it must jump ahead of every unpinned tab.
    state.set_pinned(second_id, true);
    let order: Vec<usize> = state.active_pane_tabs().iter().map(|t| t.id).collect();
    assert_eq!(order[0], second_id, "pinned tab is grouped first");
    assert!(state.active_pane_tabs()[0].pinned);
    assert!(!state.active_pane_tabs()[1].pinned);

    // Unpinning moves it to the head of the unpinned group (right after
    // any still-pinned tabs), mirroring Chrome/Explorer behaviour.
    state.set_pinned(second_id, false);
    let order: Vec<usize> = state.active_pane_tabs().iter().map(|t| t.id).collect();
    assert_eq!(order, vec![second_id, first_id]);
    assert!(!state.active_pane_tabs()[0].pinned);
}

#[test]
fn test_close_other_tabs_keeps_target() {
    let mut state = app();
    let first = state.active_pane_tabs()[0].id;
    state.add_tab();
    state.add_tab();
    assert_eq!(state.active_pane_tabs().len(), 3);
    state.close_other_tabs(first);
    let ids: Vec<usize> = state.active_pane_tabs().iter().map(|t| t.id).collect();
    assert_eq!(ids, vec![first]);
}

#[test]
fn test_split_flag_drives_pane_count() {
    let mut state = app();
    assert_eq!(state.panes(), 1);
    // The dual-pane toggle lives on NovaApp (needs a window); the state side
    // is the plain `split` flag, driven directly here.
    state.set_split(true);
    assert!(state.is_split());
    assert_eq!(state.panes(), 2);
    state.set_active_pane(1);
    assert_eq!(state.active_pane(), 1);
    state.set_split(false);
    assert_eq!(state.panes(), 1);
    assert_eq!(state.active_pane(), 0, "collapsing resets to the left pane");
}

#[test]
fn test_tab_width_pinned_vs_normal() {
    assert_eq!(tab_width(true), 46.0, "pinned tabs are icon-sized");
    assert_eq!(tab_width(false), 140.0, "normal tabs have a fixed width");
}

#[test]
fn test_tab_index_at_midpoint_math() {
    // Two tabs of width 140 at x 8 and 152 (gap 4); midpoints 78 and 322.
    let widths = vec![140.0, 140.0];
    let starts = vec![8.0f32, 152.0f32];
    assert_eq!(tab_index_at(&widths, &starts, 10.0), Some(0));
    assert_eq!(tab_index_at(&widths, &starts, 77.0), Some(0), "first half of tab 0");
    assert_eq!(tab_index_at(&widths, &starts, 78.0), Some(1), "midpoint belongs to the next tab");
    assert_eq!(tab_index_at(&widths, &starts, 79.0), Some(1), "second half of tab 0");
    assert_eq!(tab_index_at(&widths, &starts, 160.0), Some(1));
    assert_eq!(tab_index_at(&widths, &starts, 400.0), None, "beyond the last tab");
    assert_eq!(tab_index_at(&[], &[], 10.0), None);
}

#[test]
fn test_preview_load_text_file() {
    let dir = std::env::temp_dir().join(format!("nova-p4-prev-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("note.txt");
    std::fs::write(&file, "line one\nline two\n").unwrap();

    match nova_explorer::preview::load(&file) {
        PreviewContent::Text { text, truncated } => {
            assert!(!truncated);
            assert!(text.contains("line one"));
        }
        other => panic!("expected text preview, got {:?}", other),
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_preview_load_directory_is_meta() {
    let dir = std::env::temp_dir().join(format!("nova-p4-dir-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    match nova_explorer::preview::load(&dir) {
        PreviewContent::Meta { is_dir, items, .. } => {
            assert!(is_dir);
            assert!(items.is_some(), "folder preview counts children");
        }
        other => panic!("expected folder metadata, got {:?}", other),
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_preview_load_missing_file_is_error() {
    let path = std::env::temp_dir().join(format!("nova-p4-gone-{}.txt", std::process::id()));
    assert!(matches!(
        nova_explorer::preview::load(&path),
        PreviewContent::Error(_)
    ));
}
