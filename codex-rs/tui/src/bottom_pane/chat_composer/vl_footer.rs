//! codex-vl footer extension lane.
//!
//! Fork-owned passive context must never replace the configurable upstream
//! status line. This module reserves one extra row below the upstream footer
//! when VL context is present. The parent composer contains only small layout
//! and render hooks, keeping future upstream merges localized.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Stylize;
use ratatui::text::Line;

use super::ChatComposer;
use super::ComposerRenderOptions;
use crate::bottom_pane::footer::render_footer_line;
use crate::line_truncation::truncate_line_with_ellipsis_if_overflow;
use crate::ui_consts::FOOTER_INDENT_COLS;

impl ChatComposer {
    pub(crate) fn set_loop_context_label(&mut self, label: Option<String>) -> bool {
        if self.footer.loop_context_label == label {
            return false;
        }
        self.footer.loop_context_label = label;
        true
    }

    /// codex-vl: read-only accessor used by Vivling live-context sync.
    pub(crate) fn active_agent_label(&self) -> Option<&str> {
        self.footer.active_agent_label.as_deref()
    }

    pub(super) fn has_vl_footer_context(&self) -> bool {
        self.footer
            .loop_context_label
            .as_deref()
            .is_some_and(|label| !label.trim().is_empty())
    }

    /// Rows the VL lane adds when there is a footer to sit under at all.
    /// One function, so the reservation and the measurement cannot drift.
    pub(super) fn vl_footer_rows(&self) -> u16 {
        u16::from(self.has_vl_footer_context())
    }

    /// Add a fork-owned row only when the upstream footer already has a row.
    /// A zero-height upstream footer remains authoritative (for example while
    /// shutdown UI intentionally suppresses footer output).
    pub(super) fn vl_lane_rows(&self, footer_height: u16) -> u16 {
        if footer_height > 0 {
            self.vl_footer_rows()
        } else {
            0
        }
    }

    /// Decide once whether the lane gets its own row at this size.
    ///
    /// The lane sits below everything upstream paints, so upstream code always
    /// works on the area above it and never learns that it exists.
    pub(super) fn vl_lane_areas(
        &self,
        area: Rect,
        options: ComposerRenderOptions<'_>,
    ) -> (Rect, Option<Rect>) {
        if !self.has_vl_footer_context() || area.height < 2 {
            return (area, None);
        }
        // One decision for both the measurement and the frame: the lane needs an
        // upstream footer row (a zero-height footer is authoritative) and a row to
        // spare below the content upstream would paint.
        let (plain, footer_height) = self.plain_rows(area.width, options);
        if self.vl_lane_rows(footer_height) == 0 || plain > area.height - 1 {
            return (area, None);
        }
        let content = Rect {
            height: area.height - 1,
            ..area
        };
        let lane = Rect {
            y: area.y + area.height - 1,
            height: 1,
            ..area
        };
        (content, Some(lane))
    }

    pub(super) fn render_vl_footer_context(&self, area: Option<Rect>, buf: &mut Buffer) {
        let Some(area) = area else {
            return;
        };
        let Some(label) = self
            .footer
            .loop_context_label
            .as_deref()
            .filter(|label| !label.trim().is_empty())
        else {
            return;
        };
        let available_width = area.width.saturating_sub(FOOTER_INDENT_COLS as u16) as usize;
        let line = truncate_line_with_ellipsis_if_overflow(
            Line::from(label.to_string()).dim(),
            available_width,
        );
        render_footer_line(area, buf, line);
    }
}

#[cfg(test)]
mod tests {
    use ratatui::buffer::Buffer;
    use ratatui::crossterm::event::KeyCode;
    use ratatui::crossterm::event::KeyEvent;
    use ratatui::layout::Rect;
    use ratatui::text::Line;
    use tokio::sync::mpsc::unbounded_channel;

    use super::super::TranscriptFooter;
    use super::ChatComposer;
    use super::ComposerRenderOptions;
    use crate::app_event::AppEvent;
    use crate::app_event_sender::AppEventSender;
    use crate::bottom_pane::footer::FooterMode;
    use crate::render::renderable::Renderable;

    fn rendered_rows(buf: &Buffer, area: Rect) -> Vec<String> {
        (0..area.height)
            .map(|y| {
                (0..area.width)
                    .map(|x| buf[(x, y)].symbol().chars().next().unwrap_or(' '))
                    .collect()
            })
            .collect()
    }

    fn composer_with_status_line() -> ChatComposer {
        let (tx, _rx) = unbounded_channel::<AppEvent>();
        let sender = AppEventSender::new(tx);
        let mut composer = ChatComposer::new(
            /*has_input_focus*/ true,
            sender,
            /*enhanced_keys_supported*/ false,
            "Ask Codex to do anything".to_string(),
            /*disable_paste_burst*/ false,
        );
        composer.set_status_line_enabled(/*enabled*/ true);
        composer.set_status_line(Some(Line::from("model · cwd · Context 0% used").into()));
        composer
    }

    #[test]
    fn loop_context_renders_below_status_line_without_replacing_it() {
        let mut composer = composer_with_status_line();
        let base_height = composer.desired_height(57);
        assert!(composer.set_loop_context_label(Some(
            "loops: 1 · owner: main · next: codex-vl-manager-boundary".to_string(),
        )));
        assert_eq!(composer.desired_height(57), base_height + 1);

        let area = Rect::new(0, 0, 57, composer.desired_height(57));
        let mut buf = Buffer::empty(area);
        composer.render(area, &mut buf);
        let rows = rendered_rows(&buf, area);
        let status_row = rows
            .iter()
            .position(|row| row.contains("model · cwd"))
            .expect("status line should remain visible");
        // The upstream hint row keeps its place right below the status line.
        let hint_row = rows
            .iter()
            .position(|row| row.contains("for shortcuts"))
            .expect("the upstream hint row should remain visible");
        let loop_row = rows
            .iter()
            .position(|row| row.contains("loops: 1"))
            .expect("loop context should be visible");

        assert_eq!(hint_row, status_row + 1);
        assert_eq!(loop_row, status_row + 2);
        assert_eq!(
            loop_row as u16,
            area.height - 1,
            "the VL lane is the last row of the composer"
        );
    }

    fn composer_without_status_line() -> ChatComposer {
        let (tx, _rx) = unbounded_channel::<AppEvent>();
        let sender = AppEventSender::new(tx);
        ChatComposer::new(
            /*has_input_focus*/ true,
            sender,
            /*enhanced_keys_supported*/ false,
            "Ask Codex to do anything".to_string(),
            /*disable_paste_burst*/ false,
        )
    }

    fn render_rows_at(
        composer: &ChatComposer,
        width: u16,
        height: u16,
        options: ComposerRenderOptions<'_>,
    ) -> Vec<String> {
        let area = Rect::new(0, 0, width, height);
        let mut buf = Buffer::empty(area);
        composer.render_with_options(area, &mut buf, /*mask_char*/ None, options);
        rendered_rows(&buf, area)
    }

    /// codex-vl: the lane may only ever be the last row, or not be there at all.
    ///
    /// For every height around the measured one, a composer with the lane must
    /// render exactly like the same composer without it at one row less, plus
    /// the lane on the bottom row, or exactly like the composer without it at
    /// the same height when the lane did not fit. The cursor has to land in the
    /// same place the frame shows.
    fn assert_lane_contract<'a>(
        with_lane: &ChatComposer,
        without_lane: &ChatComposer,
        options_for: impl Fn() -> ComposerRenderOptions<'a>,
    ) {
        for width in [20u16, 57, 80, 120] {
            let desired = with_lane.desired_height(width);
            // The lane has to be there at the measured height: a lane that is
            // never painted would satisfy the rest of this by accident.
            let at_desired = render_rows_at(with_lane, width, desired, options_for());
            assert!(
                at_desired[desired as usize - 1].contains("loops:"),
                "width={width}: the lane must be painted at the measured height, got {at_desired:#?}"
            );
            let cursor_at_desired =
                with_lane.cursor_pos_with_options(Rect::new(0, 0, width, desired), options_for());
            let cursor_plain = without_lane
                .cursor_pos_with_options(Rect::new(0, 0, width, desired - 1), options_for());
            assert_eq!(
                cursor_at_desired, cursor_plain,
                "width={width}: the cursor must sit where the frame without the lane at one row less puts it"
            );

            for height in 1..=desired + 4 {
                let with = render_rows_at(with_lane, width, height, options_for());
                let plain_at_height = render_rows_at(without_lane, width, height, options_for());
                let plain_one_less = render_rows_at(without_lane, width, height - 1, options_for());
                let lane_on_bottom = height > 1
                    && with[..height as usize - 1] == plain_one_less[..]
                    && with[height as usize - 1].contains("loops:");
                let lane_absent = with == plain_at_height;
                assert!(
                    lane_on_bottom || lane_absent,
                    "width={width} height={height}: the lane must be the last row or absent\n\
                     with={with:#?}\n plain at {height}={plain_at_height:#?}"
                );
                if lane_on_bottom {
                    let cursor = with_lane
                        .cursor_pos_with_options(Rect::new(0, 0, width, height), options_for());
                    let cursor_plain = without_lane
                        .cursor_pos_with_options(Rect::new(0, 0, width, height - 1), options_for());
                    assert_eq!(
                        cursor, cursor_plain,
                        "width={width} height={height}: the cursor must match the frame with the lane"
                    );
                }
            }
        }
    }

    #[test]
    fn the_lane_is_the_last_row_or_absent() {
        for status in [true, false] {
            for popup_open in [false, true] {
                for warning_count in [0usize, 1, 2] {
                    let build = |lane: bool| {
                        let mut composer = if status {
                            composer_with_status_line()
                        } else {
                            composer_without_status_line()
                        };
                        if lane {
                            composer
                                .set_loop_context_label(Some("loops: 1 · owner: main".to_string()));
                        }
                        if popup_open {
                            for ch in ['/', 'm'] {
                                composer.handle_key_event(KeyEvent::from(KeyCode::Char(ch)));
                            }
                        }
                        composer
                    };
                    assert_lane_contract(&build(true), &build(false), move || {
                        ComposerRenderOptions {
                            warning_count,
                            ..ComposerRenderOptions::default()
                        }
                    });
                }
            }
        }
    }

    #[test]
    fn no_upstream_footer_row_means_no_lane_row() {
        let mut composer = composer_without_status_line();
        composer.set_loop_context_label(Some("loops: 1".to_string()));
        assert_eq!(
            composer.vl_lane_rows(/*footer_height*/ 0),
            0,
            "a zero-height upstream footer keeps the lane out"
        );
        assert_eq!(composer.vl_lane_rows(/*footer_height*/ 1), 1);
    }

    #[test]
    fn the_lane_keeps_the_unfocused_frame_identical() {
        let build = |lane: bool| {
            let mut composer = composer_with_status_line();
            if lane {
                composer.set_loop_context_label(Some("loops: 1".to_string()));
            }
            composer
        };
        let options = ComposerRenderOptions {
            unfocused: true,
            ..ComposerRenderOptions::default()
        };
        let with = render_rows_at(&build(true), 57, 8, options);
        let without = render_rows_at(&build(false), 57, 8, options);
        assert_eq!(with, without, "an unfocused frame carries no lane row");
    }

    #[test]
    fn the_lane_is_the_last_row_with_the_shortcut_overlay_and_a_transcript_footer() {
        let build_overlay = |lane: bool| {
            let mut composer = composer_without_status_line();
            composer.footer.mode = FooterMode::ShortcutOverlay(Default::default());
            if lane {
                composer.set_loop_context_label(Some("loops: 1".to_string()));
            }
            composer
        };
        assert_lane_contract(&build_overlay(true), &build_overlay(false), || {
            ComposerRenderOptions::default()
        });

        let footer = TranscriptFooter {
            text: vec![Line::from("Find: needle")].into(),
            cursor_column: None,
            is_interactive: false,
        };
        let build_transcript = |lane: bool| {
            let mut composer = composer_without_status_line();
            if lane {
                composer.set_loop_context_label(Some("loops: 1".to_string()));
            }
            composer
        };
        let (with_lane, without_lane) = (build_transcript(true), build_transcript(false));
        assert_lane_contract(&with_lane, &without_lane, || ComposerRenderOptions {
            footer: Some(&footer),
            ..ComposerRenderOptions::default()
        });
    }

    #[test]
    fn constrained_footer_preserves_upstream_row_before_vl_context() {
        let mut composer = composer_with_status_line();
        composer.set_loop_context_label(Some("loops: 1".to_string()));
        let area = Rect::new(0, 0, 57, 1);

        let (base, vl) = composer.vl_lane_areas(area, ComposerRenderOptions::default());

        assert_eq!(base, area);
        assert_eq!(vl, None);
    }
}
