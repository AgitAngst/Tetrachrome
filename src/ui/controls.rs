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
        let mut list = panel("presets", u.p).w(px(236.)).flex_none().child(u.title(tr("Presets", "Пресеты")));
        let query = if a.mode == Mode::Pack { self.query.to_lowercase() } else { String::new() };
        let mut found = false;
        for (i, p) in a.presets.iter().enumerate() {
            if !p.name.to_lowercase().contains(&query) {
                continue;
            }
            found = true;
            let (title, detail) = p.name.split_once(" — ").unwrap_or((&p.name, &p.label));
            list = list.child(
                u.item(i == a.selected, p.name.clone(), move |d| d.app.select_preset(i))
                    .label(title.to_owned())
                    .secondary(detail.to_owned()),
            );
        }
        if !found {
            list = list.child(u.note(tr("No matching presets", "Нет подходящих пресетов")))
        }
        let i = a.selected;
        let mut tools = row()
            .child(u.button(tr("New", "Новый"), |d| d.app.new_preset()))
            .child(u.button(tr("Copy", "Копия"), |d| d.app.duplicate_preset()))
            .child(u.button(tr("Save", "Сохранить"), |d| d.app.save_preset()))
            .child(u.button(tr("Revert", "Сбросить"), |d| d.app.revert_preset()).disabled(!a.modified()));
        if !a.current().builtin {
            tools = tools
                .child(u.icon(Icon::ArrowUp, tr("Move up", "Выше"), move |d| d.app.move_preset(i, true)))
                .child(u.icon(Icon::ArrowDown, tr("Move down", "Ниже"), move |d| d.app.move_preset(i, false)))
                .child(u.button(tr("Delete", "Удалить"), move |d| d.app.dialog = Some(Dialog::DeletePreset(i))));
        }
        list = list.child(tools).child(u.button(
            if self.advanced {
                tr("Hide preset fields", "Скрыть параметры")
            } else {
                tr("Edit preset fields", "Параметры пресета")
            },
            |d| d.advanced ^= true,
        ));
        if !self.advanced {
            return list;
        }
        let mut tools = row();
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
                .child(u.title(tr("Channels", "Каналы")))
                .child(u.note(format!("{} / {}", a.source_sizes().len(), a.work.channels().len())))
                .child(div().flex_1())
                .child(u.toggle(a.work.alpha, tr("Alpha", "Альфа"), |d| d.app.work.alpha ^= true))
                .child(u.button(tr("Clear", "Очистить"), |d| d.app.clear_all()))
                .child(u.button(tr("Reload", "Перечитать"), |d| d.app.reload_sources())),
        );
        for &c in a.work.channels() {
            let i = c.index();
            let s = &a.work.slots[i];
            let title = row()
                .gap_2()
                .child(
                    div()
                        .w(px(28.))
                        .h(px(28.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_md()
                        .bg(u.p.raised)
                        .text_color(if u.p.dark {
                            [rgb(0xff9595), rgb(0x83dfae), rgb(0x90bdff), u.p.text][i]
                        } else {
                            [rgb(0xa71d30), rgb(0x17623a), rgb(0x17529e), u.p.text][i]
                        })
                        .font_weight(FontWeight::BOLD)
                        .child(c.letter()),
                )
                .child(u.edit(tr("Role", "Роль"), &s.role, i, |a, i, v| {
                    a.work.slots[i].role = v.into();
                    true
                }))
                .child(div().flex_1())
                .child(u.button(tr("Open…", "Открыть…"), move |d| d.app.pick_images(LoadTarget::Slot(c))))
                .child(
                    u.button(tr("Library", "Библиотека"), move |d| d.library = Some(c)).disabled(a.library.is_empty()),
                )
                .child(
                    u.icon(
                        Icon::Close,
                        format!("{} {}", tr("Clear channel", "Очистить канал"), c.letter()),
                        move |d| d.app.clear_slot(c),
                    )
                    .disabled(a.slots[i].is_none()),
                );
            let source_line = if let Some(src) = &a.slots[i] {
                row()
                    .gap_2()
                    .child(img(self.thumbs[&src.id].clone()).size(px(44.)).object_fit(ObjectFit::Contain))
                    .child(
                        col()
                            .gap_1()
                            .flex_1()
                            .child(div().truncate().child(src.name.clone()))
                            .child(u.note(format!("{} × {}   {}", src.width, src.height, src.format))),
                    )
            } else {
                row()
                    .h(px(44.))
                    .justify_center()
                    .rounded_md()
                    .bg(u.p.field)
                    .child(u.note(tr("Drop a texture here", "Перетащите текстуру сюда")))
            };
            let mut options = row()
                .gap_2()
                .child(
                    u.segments(
                        ["source-r", "source-g", "source-b", "source-a"][i],
                        tr("Read channel", "Исходный канал"),
                        s.source,
                        SourceChannel::ALL
                            .map(|ch| (ch, if ch == SourceChannel::Lum { tr("Luma", "Яркость") } else { ch.label() })),
                        move |d, v, _| d.app.work.slots[i].source = v,
                    ),
                )
                .child(u.toggle(s.invert, tr("Invert", "Инверсия"), move |d| d.app.work.slots[i].invert ^= true))
                .child(u.toggle(s.srgb, "sRGB → linear", move |d| d.app.work.slots[i].srgb ^= true));
            if a.slots[i].is_none() || self.advanced {
                options = options.child(u.edit(tr("Fill", "Заливка"), s.fill, i, |a, i, v| {
                    let Ok(n) = v.parse() else { return false };
                    a.work.slots[i].fill = n;
                    true
                }));
            }
            if self.advanced {
                options =
                    options.child(u.edit(tr("Suffixes", "Суффиксы"), s.suffixes.join(", "), i, |a, i, v| {
                        a.work.slots[i].suffixes =
                            v.split(',').map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned).collect();
                        true
                    }));
            }
            list = list.child(
                col()
                    .flex_none()
                    .rounded_md()
                    .bg(u.p.card)
                    .p_3()
                    .child(title)
                    .child(source_line)
                    .child(options)
                    .on_drop(u.cx.listener(move |d, paths: &ExternalPaths, _, cx| {
                        let mut files = batch::expand(paths.paths().to_vec());
                        if files.len() == 1 {
                            d.app.open_files(std::mem::take(&mut files), LoadTarget::Slot(c))
                        } else {
                            d.app.open_paths(files)
                        }
                        cx.stop_propagation();
                        cx.notify()
                    })),
            );
        }
        list
    }
    pub(super) fn output(&self, u: &Controls) -> Div {
        let a = &self.app;
        let o = &a.output;
        let pack = a.mode == Mode::Pack;
        let mut panel = panel("output", u.p).flex_1().min_h_0().child(u.title(tr("Output", "Результат")));
        if pack {
            panel = panel.child(self.preview(u))
        }
        let formats = row()
            .gap_2()
            .child(u.segments(
                "format",
                tr("Format", "Формат"),
                o.format,
                OutputFormat::ALL.map(|f| (f, f.label())),
                |d, f, _| {
                    d.app.output.format = f;
                    d.app.output.sixteen &= f.supports_16bit()
                },
            ))
            .child(
                u.toggle(o.sixteen, tr("16 bit", "16 бит"), |d| d.app.output.sixteen ^= true)
                    .disabled(!o.format.supports_16bit()),
            );
        let mut sizes = row().child(u.segments(
            "size",
            tr("Dimensions", "Разрешение"),
            o.policy,
            [
                (SizePolicy::Largest, tr("Largest", "По большей")),
                (SizePolicy::Smallest, tr("Smallest", "По меньшей")),
                (SizePolicy::Custom, tr("Custom", "Свой")),
            ],
            |d, v, _| d.app.output.policy = v,
        ));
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
            .child(u.note(tr("Format", "Формат")))
            .child(formats)
            .when(!o.format.supports_16bit(), |p| {
                p.child(u.note(tr("TGA supports 8-bit output only", "TGA поддерживает только 8 бит")))
            })
            .child(u.note(tr("Dimensions", "Разрешение")))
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
                    .child(u.icon(
                        Icon::Info,
                        tr("Filename placeholders", "Подстановки имени файла"),
                        |d| d.help = Some(crate::naming::tokens().map(|(k, v)| format!("{k}: {v}")).join("\n")),
                    )),
            )
            .child(
                row()
                    .child(u.button(tr("Folder…", "Папка…"), |d| d.app.pick_output_folder()))
                    .child(u.button(tr("Default", "По умолчанию"), |d| d.app.output.folder = None)),
            )
            .child(u.note(dir.map(|d| d.display().to_string()).unwrap_or_default()));
        let mut footer = col().flex_none().p_3().border_t_1().border_color(u.p.border);
        if pack {
            footer = footer.child(div().truncate().child(a.output_name()));
            if let Err(reason) = a.can_export() {
                footer = footer.child(u.note(reason))
            }
        } else {
            panel = panel.child(u.switch(
                o.overwrite,
                tr("Replace existing files", "Заменять существующие файлы"),
                |d| d.app.output.overwrite ^= true,
            ))
        }
        if !pack && a.batch_enabled().is_empty() {
            footer = footer.child(
                u.note(tr("Select at least one matching material.", "Выберите хотя бы один подходящий материал.")),
            )
        }
        let disabled = if pack {
            a.can_export().is_err() || a.loading > 0
        } else {
            a.batch.run.is_some() || a.batch_enabled().is_empty()
        };
        col().w(px(u.output_width())).h_full().flex_none().rounded_md().bg(u.p.surface).gap_0().child(panel).child(
            footer.child(u.action(Kind::Primary, tr("Export", "Экспорт"), |d, _, _| d.export()).disabled(disabled)),
        )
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
        if b.files.is_empty() {
            list = list.child(u.title(tr("Add material textures", "Добавьте карты материалов"))).child(u.note(tr(
                "Drop a folder here. File suffixes determine the channel for each material.",
                "Перетащите сюда папку. Суффиксы файлов определяют каналы каждого материала.",
            )))
        }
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
        let query = self.query.to_lowercase();
        let mut found = false;
        for g in &b.plan.groups {
            let key = g.base.to_lowercase();
            if !key.contains(&query) {
                continue;
            }
            found = true;
            list = list.child(
                u.toggle(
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
        if !query.is_empty() {
            list = list.child(u.note(if found {
                tr(
                    "Export includes all selected materials, even hidden ones.",
                    "Экспортируются все выбранные материалы, включая скрытые.",
                )
            } else {
                tr(
                    "No matches. Export still includes selected materials.",
                    "Совпадений нет. Выбранные материалы по-прежнему экспортируются.",
                )
            }))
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
        let mut page = panel("dialog", u.p)
            .w(px(580.))
            .max_h((u.viewport.height - px(64.)).min(px(640.)))
            .p_5()
            .gap_3()
            .rounded_xl()
            .border_1()
            .border_color(u.p.border);
        if self.restart_prompt {
            return page.child(self.restart_dialog(u));
        }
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
            page = page.child(self.preferences(u))
        }
        page.child(row().justify_end().child(u.action(Kind::Ghost, tr("Close", "Закрыть"), Self::close)))
    }
}
