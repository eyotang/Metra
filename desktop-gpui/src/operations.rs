use super::*;
use gpui_kit::component::progress::Progress;
use metra_lib::updater::{DownloadProgress, UpdateStatus};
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

#[derive(Clone, Copy)]
enum UpdateAction {
    Check(Option<AnyWindowHandle>),
    Download,
    Apply,
}

fn download_detail(progress: DownloadProgress, t: I18n) -> (Option<u64>, String) {
    let mb = |bytes| {
        let text = format!("{:.1} MB", bytes as f64 / 1_000_000.);
        if matches!(t.locale, "fr" | "de" | "ru") {
            text.replace('.', ",")
        } else {
            text
        }
    };
    let downloaded = mb(progress.downloaded);
    let (percent, mut detail) = if let Some(total) = progress.total.filter(|&n| n > 0) {
        let percent = progress.downloaded.min(total) * 100 / total;
        (
            Some(percent),
            t.format(
                "update.downloadingProgress",
                &[
                    ("percent", percent.to_string()),
                    ("downloaded", downloaded),
                    ("total", mb(total)),
                ],
            ),
        )
    } else {
        (
            None,
            t.format("update.downloadingBytes", &[("downloaded", downloaded)]),
        )
    };
    if progress.speed > 0 {
        detail.push_str(&format!(" · {}/s", mb(progress.speed)));
    }
    (percent, detail)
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
        self.run_update(UpdateAction::Check(panel), cx);
    }

    fn run_update(&mut self, action: UpdateAction, cx: &mut Context<Self>) {
        if self.update_task.is_some() {
            return;
        }
        self.update_feedback = None;
        let updater = self.updater.clone();
        // The shared status holds the latest sample, so a slow frame needs only one wakeup.
        let (sender, progress) = async_channel::bounded(1);
        let work = cx.background_executor().spawn(async move {
            let changed = || {
                let _ = sender.try_send(());
            };
            let result = match action {
                UpdateAction::Check(None) => {
                    updater.check();
                    Ok(false)
                }
                UpdateAction::Check(Some(_)) => updater.check_and_download(changed).map(|_| false),
                UpdateAction::Download => updater.download(changed).map(|_| false),
                UpdateAction::Apply => updater.apply(),
            };
            drop(sender);
            result
        });
        self.update_task = Some(cx.spawn(async move |this, cx| {
            while progress.recv().await.is_ok() {
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    return;
                }
            }
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if let UpdateAction::Check(panel) = action {
                    let mut status = this.updater.status();
                    if let Err(error) = result {
                        status.error = Some(error);
                    }
                    this.finish_update_check(panel, status, cx);
                } else {
                    this.update_task = None;
                    match result {
                        Ok(true) => cx.quit(),
                        Ok(false) => {}
                        Err(error) => this.update_feedback = Some(UpdateFeedback::Error(error)),
                    }
                    cx.notify();
                }
            });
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
    pub(super) fn login(&mut self, provider: metra_lib::model::Provider, cx: &mut Context<Self>) {
        if self.login_task.is_some() {
            return;
        }
        self.error = None;
        let service = self.service.clone();
        let work = cx
            .background_executor()
            .spawn(async move { metra_lib::desktop_actions::login_provider(&service, provider) });
        let task = cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                this.login_task = None;
                this.error = result.err();
                cx.notify();
            });
        });
        self.login_task = Some((provider, task));
        cx.notify();
    }
    pub(super) fn update_strip(
        &self,
        status: &UpdateStatus,
        t: I18n,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let active = self.update_task.is_some();
        let title = |key| {
            t.format(
                key,
                &[("version", status.version.clone().unwrap_or_default())],
            )
        };
        let mut strip = div()
            .id("update-strip")
            .max_h(relative(0.4))
            .overflow_y_scroll()
            .v_flex()
            .flex_shrink_0()
            .gap(px(6.))
            .px(px(16.))
            .py(px(10.))
            .border_t_1()
            .border_color(rgba(0xb6a0ff42))
            .bg(rgb(0x1d2031));
        let release = Button::new("open-release")
            .small()
            .ghost()
            .h(px(26.))
            .text_color(rgb(0xc4b6ff))
            .label(t.t("update.openRelease"))
            .on_click(cx.listener(|this, _, _, cx| {
                if let Err(error) = this.updater.open_release() {
                    this.update_feedback = Some(UpdateFeedback::Error(error));
                    cx.notify();
                }
            }));
        if status.downloading {
            let title = title("update.downloadingTitle");
            let (percent, detail) = status
                .progress
                .map(|progress| download_detail(progress, t))
                .unwrap_or_else(|| (None, t.t("update.starting")));
            return strip
                .child(
                    div()
                        .h_flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .id("downloading-update")
                                .role(Role::Status)
                                .font_weight(typography::CONTROL_WEIGHT)
                                .child(title.clone()),
                        )
                        .child(release),
                )
                .child(
                    Progress::new("update-progress")
                        .accessibility_label(title)
                        .with_size(px(4.))
                        .color(rgb(0xb6a0ff))
                        .loading(percent.is_none())
                        .value(percent.unwrap_or_default() as f32),
                )
                .child(
                    div()
                        .text_size(px(10.))
                        .text_color(rgb(0xb8c1d4))
                        .child(detail),
                )
                .into_any_element();
        }
        let mut actions = div().h_flex().flex_wrap().gap(px(6.));
        if status.ready {
            strip = strip.child(
                div()
                    .id("downloaded-update")
                    .role(Role::Status)
                    .font_weight(typography::CONTROL_WEIGHT)
                    .child(title("update.downloadedTitle")),
            );
            let key = if self.updater.supports_install() {
                "update.restartNow"
            } else if status.portable {
                "update.showDownload"
            } else {
                "update.openPackage"
            };
            actions = actions
                .child(
                    Button::new("install-update")
                        .small()
                        .primary()
                        .h(px(28.))
                        .px(px(11.))
                        .rounded(px(7.))
                        .bg(rgb(0xb6a0ff))
                        .text_color(rgb(0x17132c))
                        .font_weight(typography::CONTROL_WEIGHT)
                        .label(t.t(key))
                        .loading(active)
                        .disabled(active)
                        .on_click(
                            cx.listener(|this, _, _, cx| this.run_update(UpdateAction::Apply, cx)),
                        ),
                )
                .child(
                    Button::new("cancel-update")
                        .small()
                        .ghost()
                        .h(px(28.))
                        .px(px(9.))
                        .label(t.t("common.cancel"))
                        .disabled(active)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.updater.cancel();
                            this.update_feedback = None;
                            cx.notify();
                        })),
                );
        } else {
            actions = actions.child(
                Button::new("retry-update")
                    .small()
                    .label(t.t("common.retry"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.check_update(Some(window.window_handle()), cx);
                    })),
            );
        }
        if let Some(UpdateFeedback::Error(error)) = &self.update_feedback {
            let error = error.clone();
            strip = strip.child(
                div()
                    .id("update-error")
                    .role(Role::Status)
                    .text_color(rgb(0xf2c675))
                    .tooltip(move |window, cx| {
                        gpui_kit::component::tooltip::Tooltip::new(error.clone()).build(window, cx)
                    })
                    .child(t.t("update.failed")),
            );
            if status.version.is_some() {
                actions = actions.child(release);
            }
        }
        strip.child(actions).into_any_element()
    }

    pub(super) fn update_banner(
        &self,
        status: &UpdateStatus,
        t: I18n,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let version = status.version.clone()?;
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
        if let Some(notes) = status.notes.clone() {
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
                Button::new("download-update")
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
                    .label(t.t(if status.can_download {
                        "native.openRelease"
                    } else {
                        "update.openRelease"
                    }))
                    .disabled(self.update_task.is_some())
                    .on_click(
                        cx.listener(|this, _, _, cx| this.run_update(UpdateAction::Download, cx)),
                    ),
            )
            .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Duration, UpdateSchedule, UpdateStatus};

    #[::core::prelude::v1::test]
    fn progress_includes_the_speed_even_when_size_is_unknown() {
        use super::{DownloadProgress, I18n, download_detail};
        let sample = DownloadProgress {
            downloaded: 34_600_000,
            total: Some(45_400_000),
            speed: 2_300_000,
        };
        let language = I18n { locale: "zh-CN" };
        let (percent, text) = download_detail(sample, language);
        assert_eq!(percent, Some(76));
        assert_eq!(text, "已完成 76% · 34.6 MB / 45.4 MB · 2.3 MB/s");
        let (percent, text) = download_detail(
            DownloadProgress {
                total: None,
                ..sample
            },
            language,
        );
        assert_eq!(percent, None);
        assert_eq!(text, "已下载 34.6 MB · 2.3 MB/s");
    }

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
