use super::*;
use crate::app::Dialog;
use std::sync::atomic::Ordering;

type Apply = fn(&mut Studio, usize, &str) -> bool;
pub(super) struct Editor {
    input: Entity<TextInput>,
    title: String,
    index: usize,
    apply: Apply,
    error: bool,
}
impl Controls<'_, '_> {
    fn edit(&self, title: &'static str, value: impl ToString, index: usize, apply: Apply) -> Button {
        let value = value.to_string();
        let p = self.p;
        self.action(Kind::Secondary, format!("{title}: {value}"), move |d, w, cx| {
            let focus = cx.focus_handle();
            w.focus(&focus, cx);
            let input = cx.new(|_| TextInput::new(p, title, focus).value(value.clone()));
            d.edit = Some(Editor { input, title: title.into(), index, apply, error: false });
        })
    }
}
impl Desktop {
    pub(super) fn apply(&mut self, w: &mut Window, cx: &mut Cx) {
        if let Some(e) = &mut self.edit {
            let text = e.input.read(cx).text_value().trim().to_owned();
            if !(e.apply)(&mut self.app, e.index, &text) {
                e.error = true;
                return;
            }
            self.close(w, cx)
        }
    }
    pub(super) fn presets(&self, u: &Controls) -> Stateful<Div> {
        let a = &self.app;
        let mut list = panel("presets", u.p).w(px(236.)).flex_none().child(tr("Presets", "Пресеты"));
        for (i, p) in a.presets.iter().enumerate() {
            list = list.child(u.choice(i == a.selected, &p.name, move |d| d.app.select_preset(i)));
        }
        let i = a.selected;
        let mut tools = row()
            .child(u.button(tr("New", "Новый"), |d| d.app.new_preset()))
            .child(u.button(tr("Copy", "Копия"), |d| d.app.duplicate_preset()))
            .child(u.button(tr("Save", "Сохранить"), |d| d.app.save_preset()))
            .child(u.button(tr("Revert", "Сбросить"), |d| d.app.revert_preset()).disabled(!a.modified()));
        if !a.current().builtin {
            tools = tools
                .child(u.button("↑", move |d| d.app.move_preset(i, true)))
                .child(u.button("↓", move |d| d.app.move_preset(i, false)))
                .child(u.button(tr("Delete", "Удалить"), move |d| d.app.dialog = Some(Dialog::DeletePreset(i))));
        }
        for engine in Engine::ALL {
            tools = tools.child(u.choice(a.work.engine == engine, engine.label(), move |d| d.app.work.engine = engine))
        }
        list.child(tools)
            .child(u.edit(tr("Name", "Имя"), &a.work.name, 0, |a, _, v| {
                if v.is_empty() {
                    return false;
                }
                a.work.name = v.into();
                true
            }))
            .child(u.edit(tr("Label", "Метка"), &a.work.label, 0, |a, _, v| {
                a.work.label = v.into();
                true
            }))
    }
    pub(super) fn slots(&self, u: &Controls) -> Stateful<Div> {
        let a = &self.app;
        let mut list = panel("slots", u.p).flex_1().child(
            row()
                .child(u.choice(a.work.alpha, tr("Alpha", "Альфа"), |d| d.app.work.alpha ^= true))
                .child(u.button(tr("Clear", "Очистить"), |d| d.app.clear_all()))
                .child(u.button(tr("Reload", "Перечитать"), |d| d.app.reload_sources())),
        );
        for &c in a.work.channels() {
            let i = c.index();
            let s = &a.work.slots[i];
            let mut title = row()
                .child(div().text_color(u.p.accent_text).child(c.letter()))
                .child(u.edit(tr("Role", "Роль"), &s.role, i, |a, i, v| {
                    a.work.slots[i].role = v.into();
                    true
                }))
                .child(u.button(tr("Open…", "Открыть…"), move |d| d.app.pick_images(LoadTarget::Slot(c))))
                .child(
                    u.button(tr("Library", "Библиотека"), move |d| d.library = Some(c)).disabled(a.library.is_empty()),
                )
                .child(u.button("×", move |d| d.app.clear_slot(c)));
            if let Some(src) = &a.slots[i] {
                title = title
                    .child(img(self.thumbs[&src.id].clone()).size(px(44.)).object_fit(ObjectFit::Contain))
                    .child(u.note(format!("{}  {}×{}  {}", src.name, src.width, src.height, src.format)));
            } else {
                title = title.child(u.note(tr("Drop a texture here", "Перетащите текстуру сюда")))
            }
            let mut options = row();
            for ch in SourceChannel::ALL {
                options = options.child(u.choice(ch == s.source, ch.label(), move |d| d.app.work.slots[i].source = ch))
            }
            options = options
                .child(u.choice(s.invert, tr("Invert", "Инверсия"), move |d| d.app.work.slots[i].invert ^= true))
                .child(u.choice(s.srgb, "sRGB → linear", move |d| d.app.work.slots[i].srgb ^= true))
                .child(u.edit(tr("Fill", "Заливка"), s.fill, i, |a, i, v| {
                    let Ok(n) = v.parse() else { return false };
                    a.work.slots[i].fill = n;
                    true
                }))
                .child(u.edit(tr("Suffixes", "Суффиксы"), s.suffixes.join(", "), i, |a, i, v| {
                    a.work.slots[i].suffixes =
                        v.split(',').map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned).collect();
                    true
                }));
            list = list.child(col().flex_none().rounded_md().bg(u.p.card).p_2().child(title).child(options).on_drop(
                u.cx.listener(move |d, paths: &ExternalPaths, _, cx| {
                    let mut files = batch::expand(paths.paths().to_vec());
                    if files.len() == 1 {
                        d.app.open_files(std::mem::take(&mut files), LoadTarget::Slot(c))
                    } else {
                        d.app.open_paths(files)
                    }
                    cx.stop_propagation();
                    cx.notify()
                }),
            ));
        }
        list
    }
    pub(super) fn output(&self, u: &Controls) -> Stateful<Div> {
        let a = &self.app;
        let o = &a.output;
        let pack = a.mode == Mode::Pack;
        let mut panel = panel("output", u.p).w(px(376.)).flex_none();
        if pack {
            panel = panel.child(self.preview(u))
        }
        let mut formats = row();
        for f in OutputFormat::ALL {
            formats = formats.child(u.choice(o.format == f, f.label(), move |d| {
                d.app.output.format = f;
                d.app.output.sixteen &= f.supports_16bit()
            }))
        }
        formats = formats.child(
            u.choice(o.sixteen, "16 bit", |d| d.app.output.sixteen ^= true).disabled(!o.format.supports_16bit()),
        );
        let mut sizes = row();
        for (policy, name) in [
            (SizePolicy::Largest, tr("Largest", "По большей")),
            (SizePolicy::Smallest, tr("Smallest", "По меньшей")),
            (SizePolicy::Custom, tr("Custom", "Свой")),
        ] {
            sizes = sizes.child(u.choice(o.policy == policy, name, move |d| d.app.output.policy = policy));
        }
        if o.policy == SizePolicy::Custom {
            for (i, label, n) in [(0, tr("Width", "Ширина"), o.custom.0), (1, tr("Height", "Высота"), o.custom.1)]
            {
                sizes = sizes.child(u.edit(label, n, i, |a, i, v| {
                    let Some(n) = v.parse().ok().filter(|n| (1..=MAX_SIZE).contains(n)) else { return false };
                    if i == 0 {
                        a.output.custom.0 = n
                    } else {
                        a.output.custom.1 = n
                    }
                    true
                }))
            }
        }
        if pack && a.sizes_differ() {
            panel = panel.child(u.note(tr("Source sizes differ", "Размеры карт различаются")))
        }
        let dir = if pack { a.output_dir() } else { a.batch_out_dir() };
        panel = panel
            .child(formats)
            .child(sizes)
            .child(
                row()
                    .child(u.edit(tr("Template", "Шаблон"), &o.template, 0, |a, _, v| {
                        if v.is_empty() {
                            return false;
                        }
                        a.output.template = v.into();
                        true
                    }))
                    .child(u.button("ⓘ", |d| {
                        d.help = Some(crate::naming::tokens().map(|(k, v)| format!("{k}: {v}")).join("\n"))
                    })),
            )
            .child(
                row()
                    .child(u.button(tr("Folder…", "Папка…"), |d| d.app.pick_output_folder()))
                    .child(u.button(tr("Default", "По умолчанию"), |d| d.app.output.folder = None)),
            )
            .child(u.note(dir.map(|d| d.display().to_string()).unwrap_or_default()));
        if pack {
            panel = panel.child(a.output_name());
            if let Err(reason) = a.can_export() {
                panel = panel.child(u.note(reason))
            }
        } else {
            panel = panel.child(u.choice(
                o.overwrite,
                tr("Replace existing files", "Заменять существующие файлы"),
                |d| d.app.output.overwrite ^= true,
            ))
        }
        let disabled = if pack {
            a.can_export().is_err() || a.loading > 0
        } else {
            a.batch.run.is_some() || a.batch_enabled().is_empty()
        };
        panel.child(u.action(Kind::Primary, tr("Export", "Экспорт"), |d, _, _| d.export()).disabled(disabled))
    }
    pub(super) fn batch(&self, u: &Controls) -> Stateful<Div> {
        let b = &self.app.batch;
        let mut list = panel("materials", u.p)
            .flex_1()
            .child(lang::count(b.plan.groups.len(), ["material", "materials"], ["материал", "материала", "материалов"]))
            .child(
                row()
                    .child(u.button(tr("Add folder…", "Добавить папку…"), |d| {
                        if let Some(p) = rfd::FileDialog::new().pick_folder() {
                            d.app.batch_add(vec![p])
                        }
                    }))
                    .child(
                        u.button(tr("Clear", "Очистить"), |d| d.app.batch = BatchState::default())
                            .disabled(b.run.is_some()),
                    ),
            );
        if let Some(r) = &b.run {
            list = list
                .child(format!(
                    "{} / {}  {}",
                    r.progress.done.load(Ordering::Relaxed),
                    r.total,
                    r.current().unwrap_or_default()
                ))
                .child(u.button(tr("Cancel", "Отмена"), |d| {
                    if let Some(r) = &d.app.batch.run {
                        r.progress.cancel.store(true, Ordering::Relaxed)
                    }
                }));
        }
        for g in &b.plan.groups {
            let key = g.base.to_lowercase();
            list = list.child(
                u.choice(
                    !b.disabled.contains(&key),
                    format!("{}  {}/{}", g.base, batch::filled(g, &self.app.work), self.app.work.channels().len()),
                    move |d| {
                        if !d.app.batch.disabled.remove(&key) {
                            d.app.batch.disabled.insert(key.clone());
                        }
                    },
                )
                .disabled(b.run.is_some()),
            );
        }
        for f in &b.plan.unmatched {
            list = list.child(u.note(format!("{}: {}", tr("Unmatched", "Без совпадения"), source::display_name(f))))
        }
        for (f, reason) in &b.plan.conflicts {
            list = list.child(u.note(format!("{}: {reason}", source::display_name(f))))
        }
        for (_, line) in &b.log {
            list = list.child(u.note(line.clone()))
        }
        list
    }
    pub(super) fn dialog(&self, u: &Controls) -> Stateful<Div> {
        let a = &self.app;
        let mut page = panel("dialog", u.p).w(px(560.)).max_h(px(540.));
        if let Some(e) = &self.edit {
            page = page.child(e.title.clone()).child(e.input.clone());
            if e.error {
                page = page.child(tr("Invalid value", "Недопустимое значение"))
            }
            page = page.child(u.action(Kind::Primary, tr("Apply", "Применить"), Self::apply));
        } else if let Some(c) = self.library {
            for src in &a.library {
                let src = src.clone();
                page = page.child(u.button(src.name.clone(), move |d| {
                    d.app.slots[c.index()] = Some(src.clone());
                    d.library = None
                }));
            }
        } else if let Some(text) = &self.help {
            page = page.child(text.clone())
        } else if let Some(dialog) = &a.dialog {
            let question = match dialog {
                Dialog::DeletePreset(i) => format!("{} «{}»?", tr("Delete", "Удалить"), a.presets[*i].name),
                Dialog::SwitchPreset(i) => format!(
                    "{} «{}»?",
                    tr("Discard changes and switch to", "Сбросить правки и перейти к"),
                    a.presets[*i].name
                ),
                Dialog::Overwrite(path) => format!("{} {}?", tr("Overwrite", "Заменить"), path.display()),
            };
            page = page.child(question).child(u.action(
                Kind::Danger,
                tr("Confirm", "Подтвердить"),
                |d, _, _| match d.app.dialog.take() {
                    Some(Dialog::DeletePreset(i)) => d.app.delete_preset(i),
                    Some(Dialog::SwitchPreset(i)) => d.app.force_select(i),
                    Some(Dialog::Overwrite(path)) => {
                        d.app.export(d.app.output_dir().is_some_and(|dir| dir.join(d.app.output_name()) == path))
                    }
                    None => {}
                },
            ));
        } else {
            let s = &a.settings.common;
            page = page.child(format!("Tetrachrome {}", env!("CARGO_PKG_VERSION")));
            let mut bar = row();
            for (theme, label) in [
                (ThemeChoice::System, tr("System", "Системная")),
                (ThemeChoice::Dark, tr("Dark", "Тёмная")),
                (ThemeChoice::Light, tr("Light", "Светлая")),
            ] {
                bar = bar.child(u.choice(s.theme == theme, label, move |d| {
                    d.app.settings.common.theme = theme;
                    d.app.save_settings()
                }))
            }
            for (language, label) in [(Lang::Ru, "Русский"), (Lang::En, "English")] {
                bar = bar.child(u.action(Kind::Secondary, label, move |d, _, cx| {
                    d.app.settings.common.language = language;
                    lang::set(language);
                    kit(&d.app).apply(cx);
                    d.app.save_settings()
                }))
            }
            page = page
                .child(bar)
                .child(u.choice(
                    s.check_updates,
                    tr("Check on launch", "Проверять при запуске"),
                    |d| {
                        d.app.settings.common.check_updates ^= true;
                        d.app.save_settings()
                    },
                ))
                .child(u.choice(
                    s.prerelease,
                    tr("Preview releases", "Предварительные версии"),
                    |d| {
                        d.app.settings.common.prerelease ^= true;
                        d.app.save_settings()
                    },
                ))
                .child(u.button(tr("Check for updates", "Проверить обновления"), |d| {
                    d.app.updater.check(d.app.settings.common.prerelease, None, true)
                }));
            use anvil_update::State::*;
            page = match a.updater.state() {
                Idle => page,
                Checking => page.child(tr("Checking…", "Проверка…")),
                UpToDate => page.child(tr("Up to date", "Установлена последняя версия")),
                Available(v) => page
                    .child(v.tag)
                    .child(v.notes)
                    .child(u.button(tr("Install", "Установить"), |d| d.app.updater.install())),
                Downloading { done, total, .. } => page.child(format!("{done} / {total}")),
                Ready { .. } => page.child(u.button(tr("Restart", "Перезапустить"), |d| {
                    if let Err(e) = d.app.updater.restart() {
                        d.help = Some(e)
                    }
                })),
                Failed { error, .. } => page.child(error),
            }
        }
        page.child(u.action(Kind::Ghost, tr("Close", "Закрыть"), Self::close))
    }
}
