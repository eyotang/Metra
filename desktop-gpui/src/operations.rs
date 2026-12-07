use super::*;
use metra_lib::updater::UpdateStatus;
use std::time::Duration;

const UPDATE_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);
const UPDATE_RETRY_DELAYS: [Duration; 3] = [
    Duration::from_secs(5 * 60),
    Duration::from_secs(10 * 60),
    Duration::from_secs(20 * 60),
];
const UP_TO_DATE_DURATION: Duration = Duration::from_secs(6);

#[derive(Default)]
pub(super) enum UpdateSchedule {
    #[default]
    Daily,
    Retry(usize),
    Exhausted,
}

impl UpdateSchedule {
    fn after_check(&mut self, status: &UpdateStatus, manual: bool) -> Option<Duration> {
        if status.error.is_none() {
            *self = Self::Daily;
            return Some(UPDATE_INTERVAL);
        }

        let next_retry = match *self {
            Self::Daily => 0,
            // A failed click leaves the existing retry or next daily check in place.
            _ if manual => return None,
            Self::Retry(index) => index + 1,
            Self::Exhausted => 0,
        };
        if let Some(&delay) = UPDATE_RETRY_DELAYS.get(next_retry) {
            *self = Self::Retry(next_retry);
            Some(delay)
        } else {
            *self = Self::Exhausted;
            Some(UPDATE_INTERVAL)
        }
    }
}

pub(super) enum UpdateFeedback {
    Error(String),
    UpToDate {
        panel: AnyWindowHandle,
        _dismiss: Task<()>,
    },
}

impl Dashboard {
    fn schedule_update(&mut self, delay: Duration, cx: &mut Context<Self>) {
        // Recheck unusually long server deadlines at most once per day without sending a request.
        let delay = delay
            .max(self.updater.rate_limit_wait().unwrap_or_default())
            .min(UPDATE_INTERVAL);
        self.update_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update(cx, |this, cx| {
                if this.update_task.is_some() {
                    this.schedule_update(UPDATE_RETRY_DELAYS[0], cx);
                } else if let Some(wait) = this.updater.rate_limit_wait() {
                    // A manual check may have received a later reset time since this timer was armed.
                    this.schedule_update(wait, cx);
                } else {
                    this.check_update(None, cx);
                }
            });
        }));
    }
    pub(super) fn check_update(&mut self, panel: Option<AnyWindowHandle>, cx: &mut Context<Self>) {
        if self.update_task.is_some() {
            return;
        }
        self.update_feedback = None;
        let updater = self.updater.clone();
        let work = cx.background_executor().spawn(async move {
            updater.check();
            updater.status()
        });
        self.update_task = Some(cx.spawn(async move |this, cx| {
            let status = work.await;
            let _ = this.update(cx, |this, cx| this.finish_update_check(panel, status, cx));
        }));
        cx.notify();
    }
    pub(super) fn finish_update_check(
        &mut self,
        panel: Option<AnyWindowHandle>,
        status: UpdateStatus,
        cx: &mut Context<Self>,
    ) {
        self.update_task = None;
        if let Some(delay) = self.update_schedule.after_check(&status, panel.is_some()) {
            self.schedule_update(delay, cx);
        }
        self.update_feedback = match (panel, status.error, status.version) {
            (Some(_), Some(error), _) => Some(UpdateFeedback::Error(error)),
            (Some(panel), None, None) => Some(UpdateFeedback::UpToDate {
                panel,
                _dismiss: cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(UP_TO_DATE_DURATION).await;
                    let _ = this.update(cx, |this, cx| {
                        this.update_feedback = None;
                        cx.notify();
                    });
                }),
            }),
            _ => None,
        };
        cx.notify();
    }
    fn install_update(&mut self, cx: &mut Context<Self>) {
        if self.update_task.is_some() {
            return;
        }
        let updater = self.updater.clone();
        let work = cx.background_executor().spawn(async move {
            (|| -> Result<bool, String> {
                if updater.supports_install() {
                    updater.install_windows()?;
                    Ok(true)
                } else {
                    let version = updater.available_version().ok_or("No update available")?;
                    metra_lib::desktop_actions::open_url(
                        &metra_lib::updater::release_page(&version).ok_or("Invalid version")?,
                    )?;
                    Ok(false)
                }
            })()
        });
        self.update_task = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                this.update_task = None;
                match result {
                    Ok(true) => cx.quit(),
                    Ok(false) => {}
                    Err(error) => this.error = Some(error),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
    pub(super) fn login(&mut self, cx: &mut Context<Self>) {
        if self.login_task.is_some() {
            return;
        }
        let compat = self.service.payload().settings.cursor_compat_enabled;
        let work = cx
            .background_executor()
            .spawn(async move { metra_lib::desktop_actions::login_cursor(compat) });
        self.login_task = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                this.login_task = None;
                match result {
                    Ok(true) => this.refresh_mode(true, cx),
                    Ok(false) => {}
                    Err(error) => this.error = Some(error),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
    pub(super) fn update_banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let status = self.updater.status();
        let version = status.version?;
        let t = I18n::new(self.service.payload().settings.ui_language);
        let mut view = div()
            .id("update-banner")
            .v_flex()
            .flex_shrink_0()
            .max_h(relative(0.4))
            .overflow_y_scroll()
            .mx(px(14.))
            .mt(px(12.))
            .p(px(12.))
            .rounded(px(12.))
            .border_1()
            .border_color(rgba(0xb6a0ff42))
            .bg(rgba(0xb6a0ff0b))
            .child(
                div()
                    .text_size(px(12.))
                    .line_height(px(19.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(0xd3c7ff))
                    .child(t.format("update.availableTitle", &[("version", version.clone())])),
            )
            .child(
                div()
                    .mt(px(4.))
                    .mb(px(8.))
                    .text_size(px(10.))
                    .line_height(px(16.))
                    .text_color(rgb(0xa0adc2))
                    .child(t.format(
                        "update.versionPath",
                        &[
                            ("current", env!("CARGO_PKG_VERSION").into()),
                            ("next", version),
                        ],
                    )),
            );
        if let Some(notes) = status.notes {
            let label = t.t("update.releaseNotes");
            view = view.child(
                Button::new("update-notes")
                    .ghost()
                    .h(px(28.))
                    .px(px(6.))
                    .accessibility_label(label.clone())
                    .aria_expanded(self.update_notes_expanded)
                    .child(
                        div()
                            .h_flex()
                            .w_full()
                            .justify_between()
                            .text_size(px(10.))
                            .child(label)
                            .child(
                                Icon::new(if self.update_notes_expanded {
                                    IconName::ChevronDown
                                } else {
                                    IconName::ChevronRight
                                })
                                .with_size(px(12.))
                                .text_color(rgb(0xa0adc2)),
                            ),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.update_notes_expanded = !this.update_notes_expanded;
                        cx.notify();
                    })),
            );
            if self.update_notes_expanded {
                view = view.child(
                    div()
                        .id("update-notes-body")
                        .max_h(px(96.))
                        .overflow_y_scroll()
                        .text_size(px(10.))
                        .line_height(px(16.))
                        .text_color(rgb(0xa0adc2))
                        .child(notes),
                );
            }
        }
        Some(
            view.child(
                Button::new("install-update")
                    .small()
                    .outline()
                    .self_start()
                    .max_w_full()
                    .h(px(30.))
                    .px(px(11.))
                    .rounded(px(7.))
                    .border_color(rgb(0x545868))
                    .text_color(rgb(0xa0adc2))
                    .font_weight(typography::CONTROL_WEIGHT)
                    .label(t.t(if self.updater.supports_install() {
                        "native.installUpdate"
                    } else {
                        "native.openRelease"
                    }))
                    .disabled(self.update_task.is_some())
                    .on_click(cx.listener(|this, _, _, cx| this.install_update(cx))),
            )
            .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Duration, UpdateSchedule, UpdateStatus};

    fn failed_check() -> UpdateStatus {
        let mut status = UpdateStatus::default();
        status.error = Some("check failed".into());
        status
    }

    #[::core::prelude::v1::test]
    fn three_retries_then_the_next_daily_cycle_gets_a_fresh_budget() {
        let mut schedule = UpdateSchedule::default();
        let failed = failed_check();
        for minutes in [5, 10, 20, 24 * 60, 5] {
            assert_eq!(
                schedule.after_check(&failed, false),
                Some(Duration::from_secs(minutes * 60))
            );
            assert_eq!(
                schedule.after_check(&failed, true),
                None,
                "a failed click must preserve the pending timer"
            );
        }
    }

    #[::core::prelude::v1::test]
    fn success_cancels_retries_and_manual_checks_can_start_a_new_cycle() {
        let mut schedule = UpdateSchedule::default();
        let failed = failed_check();
        for manual in [false, true] {
            assert_eq!(
                schedule.after_check(&failed, true),
                Some(Duration::from_secs(300))
            );
            assert_eq!(
                schedule.after_check(&failed, false),
                Some(Duration::from_secs(600))
            );
            assert_eq!(
                schedule.after_check(&UpdateStatus::default(), manual),
                Some(Duration::from_secs(24 * 60 * 60))
            );
        }
    }
}
