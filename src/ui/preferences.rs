use super::*;
use crate::updates::Policy;
use anvil_gpui::Progress;

impl Desktop {
    fn restart_block(&self) -> Option<&'static str> {
        if self.working() {
            Some(tr("Wait for file operations to finish.", "Дождитесь окончания работы с файлами."))
        } else if self.app.modified() {
            Some(tr("Save or revert preset changes first.", "Сначала сохраните или сбросьте правки пресета."))
        } else {
            None
        }
    }
    pub(super) fn restart_dialog(&self, u: &Controls) -> Div {
        col().child(u.title(tr("Restart Tetrachrome?","Перезапустить Tetrachrome?")))
            .child(tr("The current session will close. Unsaved texture assignments, file lists and previews will be lost.","Текущий сеанс закроется. Несохранённые назначения текстур, списки файлов и предпросмотры будут потеряны."))
            .child(row().child(u.action(Kind::Ghost,tr("Cancel","Отмена"),Self::close))
                .child(u.action(Kind::Primary,tr("Restart now","Перезапустить сейчас"),|d,w,_|{
                    if d.restart_block().is_some()||d.app.updates.client.restarting(){return}
                    match d.app.updates.client.restart(){
                        Ok(())=>w.remove_window(),
                        Err(e)=>{d.restart_prompt=false;d.help=Some(format!("{}: {e}",tr("Restart failed","Не удалось перезапустить")))}
                    }
                }).disabled(self.restart_block().is_some())))
    }
    pub(super) fn update_bar(&self, u: &Controls, details: bool) -> Div {
        let mut line = row().gap_2().px_2().py_1().rounded_md().bg(u.p.card);
        let mut extra = col().gap_1();
        let client = &self.app.updates.client;
        let later = u.action(Kind::Ghost, tr("Later", "Позже"), |d, _, _| d.app.updates.client.dismiss());
        let install = |label| u.button(label, |d| d.app.updates.client.install());
        let open = u.button(tr("Details", "Подробнее"), |d| d.app.settings_open = true);
        match &self.update {
            UpdateState::Idle => line = line.child(tr("Not checked yet", "Проверки ещё не было")),
            UpdateState::Checking => line = line.child(tr("Checking for updates…", "Проверяем обновления…")),
            UpdateState::UpToDate => line = line.child(tr("No updates available", "Нет доступных обновлений")),
            UpdateState::Available(v) => {
                line = line.child(format!("{} {}", tr("Available", "Доступна версия"), v.tag)).child(div().flex_1());
                if details {
                    if !v.notes.is_empty() {
                        extra = extra.child(
                            div().id("changes").max_h(px(120.)).overflow_y_scroll().child(u.note(v.notes.clone())),
                        )
                    }
                    if v.asset.is_some() && v.sums.is_some() {
                        line = line.child(install(tr("Install", "Установить")))
                    } else {
                        extra = extra.child(u.note(tr(
                            "No compatible archive or SHA256SUMS. Check again later.",
                            "Нет подходящего архива или SHA256SUMS. Проверьте позже.",
                        )))
                    }
                    let version = v.version.to_string();
                    line = line.child(
                        u.action(
                            Kind::Ghost,
                            tr("Skip version", "Пропустить версию"),
                            move |d, _, _| {
                                d.app.settings.common.skip_version = Some(version.clone());
                                d.app.save_settings();
                                d.app.updates.client.dismiss()
                            },
                        )
                        .disabled(self.app.settings.common.skip_version.as_ref() == Some(&v.version.to_string())),
                    );
                } else {
                    line = line.child(later).child(open)
                }
            }
            UpdateState::Downloading { update, done, total } => {
                let fraction = (*total > 0).then(|| (*done as f32 / *total as f32).min(1.));
                let pct = fraction.map(|v| format!("{:.0}%", v * 100.)).unwrap_or_default();
                line = line
                    .child(format!("{} {}  {pct}", tr("Installing", "Установка"), update.tag))
                    .child(Progress::new(u.p, "update-progress", tr("Download", "Загрузка"), fraction).width(142.));
            }
            UpdateState::Ready { update, .. } => {
                line = line
                    .child(format!("{} {}", tr("Installed", "Установлена версия"), update.tag))
                    .child(div().flex_1());
                if !details {
                    line = line.child(later)
                }
                line = line.child(
                    u.button(tr("Restart", "Перезапустить"), |d| d.restart_prompt = true)
                        .disabled(self.restart_block().is_some() || client.restarting()),
                );
                if let Some(reason) = self.restart_block() {
                    extra = extra.child(u.note(reason))
                }
            }
            UpdateState::Failed { update, error } => {
                line = line
                    .child(div().text_color(u.p.warning).child(if update.is_some() {
                        tr("Installation failed", "Ошибка установки")
                    } else {
                        tr("Check failed", "Ошибка проверки")
                    }))
                    .child(div().flex_1());
                if details {
                    extra = extra.child(u.note(error.clone()));
                    if update.as_ref().is_some_and(|v| v.asset.is_some() && v.sums.is_some()) {
                        line = line.child(install(tr("Retry installation", "Повторить установку")))
                    }
                } else {
                    line = line.child(later).child(open)
                }
            }
        }
        col().gap_1().flex_none().child(line).child(extra)
    }
    fn explanation(&self, u: &Controls, key: &'static str, label: &'static str) -> IconButton {
        u.icon(Icon::Info, label, move |d| d.explain = if d.explain == Some(key) { None } else { Some(key) })
    }
    pub(super) fn preferences(&self, u: &Controls) -> Div {
        let s = &self.app.settings.common;
        let checking =
            matches!(self.update, UpdateState::Checking | UpdateState::Downloading { .. } | UpdateState::Ready { .. });
        let mut body = col()
            .gap_3()
            .child(
                row()
                    .child(img(self.logo.clone()).size(px(32.)))
                    .child(u.title(tr("Settings", "Настройки")))
                    .child(div().flex_1())
                    .child(u.note(concat!("Tetrachrome ", env!("CARGO_PKG_VERSION")))),
            )
            .child(u.title(tr("Appearance", "Оформление")))
            .child(row().child(div().w(px(112.)).child(tr("Theme", "Тема"))).child(u.segments(
                "theme",
                tr("Theme", "Тема"),
                s.theme,
                [
                    (ThemeChoice::System, tr("System", "Системная")),
                    (ThemeChoice::Light, tr("Light", "Светлая")),
                    (ThemeChoice::Dark, tr("Dark", "Тёмная")),
                ],
                |d, v, cx| {
                    d.app.settings.common.theme = v;
                    KitSettings::set(cx, kit(&d.app));
                    d.app.save_settings();
                },
            )))
            .child(row().child(div().w(px(112.)).child(tr("Language", "Язык"))).child(u.segments(
                "language",
                tr("Language", "Язык"),
                s.language,
                [(Lang::En, "English"), (Lang::Ru, "Русский")],
                |d, v, cx| {
                    d.app.settings.common.language = v;
                    lang::set(v);
                    KitSettings::set(cx, kit(&d.app));
                    anvil_gpui::set_language(cx, v);
                    d.app.save_settings()
                },
            )))
            .child(row().child(u.title(tr("Updates", "Обновления"))).child(self.explanation(
                u,
                "mode",
                tr("How updates work", "Как работают обновления"),
            )))
            .child(
                u.segments(
                    "policy",
                    tr("Update mode", "Режим обновлений"),
                    s.policy(),
                    [
                        (Policy::Auto, tr("Automatic", "Автоматически")),
                        (Policy::Notify, tr("Notify", "Уведомлять")),
                        (Policy::Manual, tr("Manual", "Вручную")),
                    ],
                    |d, v, _| {
                        if d.app.settings.common.policy() != v {
                            d.app.settings.common.set_policy(v);
                            d.app.updates.changed();
                            d.app.save_settings()
                        }
                    },
                )
                .full(true)
                .available_width(532.),
            );
        if self.explain == Some("mode") {
            body=body.child(u.note(tr("Automatic checks GitHub on launch and daily, verifies SHA-256 and installs stable releases in the background. Notify only checks. Manual uses the button below. Restart when ready. Changing mode does not cancel an installation already in progress.","Автоматически: проверять GitHub при запуске и раз в сутки, сверять SHA-256 и устанавливать стабильные версии в фоне. Уведомлять: только проверять. Вручную: проверять по кнопке. Перезапуск по вашему выбору. Смена режима не отменяет начатую установку.")))
        }
        body = body.child(
            row()
                .child(div().flex_1().child(u.switch(
                    s.prerelease,
                    tr("Include preview releases", "Предварительные версии"),
                    |d| {
                        d.app.settings.common.prerelease ^= true;
                        d.app.updates.changed();
                        d.app.save_settings()
                    },
                )))
                .child(self.explanation(
                    u,
                    "pre",
                    tr("Preview release policy", "Правила установки предварительных версий"),
                )),
        );
        if s.prerelease || self.explain == Some("pre") {
            body = body.child(u.note(tr(
                "With previews enabled, every installation requires confirmation.",
                "При включённых предварительных версиях каждую установку нужно подтверждать.",
            )))
        }
        if let Some(version) = &s.skip_version {
            body = body.child(row().child(u.note(format!("{} {version}", tr("Skipped", "Пропущена версия")))).child(
                u.button(tr("Restore", "Вернуть"), |d| {
                    d.app.settings.common.skip_version = None;
                    d.app.save_settings()
                }),
            ))
        }
        body = body.child(self.update_bar(u, true)).child(
            row().child(
                u.button(tr("Check for updates", "Проверить обновления"), |d| {
                    d.app.updates.check(&d.app.settings.common, true)
                })
                .disabled(checking),
            ),
        );
        if let Some(t) = self.app.toasts.last()
            && t.kind == ToastKind::Error
        {
            body = body.child(div().text_color(u.p.danger).child(t.text.clone()))
        }
        body
    }
}
