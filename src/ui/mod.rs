use crate::{
    app::{App as Studio, *},
    batch, lang,
    model::*,
    platform, source,
};
use anvil_gpui::{
    Button, Kind, Lang, TextInput, ThemeChoice,
    bootstrap::KitSettings,
    gpui::{prelude::*, *},
    palette::Palette,
    taskbar,
};
use std::{cell::Cell, rc::Rc, sync::Arc, time::Duration};
mod controls;
mod sheets;
mod viewer;
use viewer::Viewer;

pub fn kit(app: &Studio) -> KitSettings {
    let c = &app.settings.common;
    KitSettings { language: c.language, theme: c.theme, ..Default::default() }
}
fn tr(en: &'static str, ru: &'static str) -> &'static str {
    if lang::russian() { ru } else { en }
}
fn row() -> Div {
    div().flex().items_center().flex_wrap().gap_1()
}
fn col() -> Div {
    div().flex().flex_col().gap_2().min_w_0()
}
fn panel(id: &'static str, p: Palette) -> Stateful<Div> {
    col().id(id).h_full().overflow_y_scroll().bg(p.surface).rounded_md().p_3()
}
type Cx<'a> = Context<'a, Desktop>;
struct Controls<'a, 'b> {
    cx: &'a Cx<'b>,
    p: Palette,
    id: Cell<usize>,
    stops: &'a std::cell::RefCell<Vec<FocusHandle>>,
}
impl Controls<'_, '_> {
    fn button(&self, label: impl Into<SharedString>, action: impl Fn(&mut Desktop) + 'static) -> Button {
        self.action(Kind::Secondary, label, move |d, _, _| action(d))
    }
    fn action(
        &self,
        kind: Kind,
        label: impl Into<SharedString>,
        action: impl Fn(&mut Desktop, &mut Window, &mut Cx) + 'static,
    ) -> Button {
        let i = self.id.get();
        self.id.set(i + 1);
        let mut stops = self.stops.borrow_mut();
        if stops.len() == i {
            stops.push(anvil_gpui::a11y::tab_stop_handle(self.cx))
        }
        Button::at(kind, self.p, ("command", i).into(), label).focus(stops[i].clone()).min_height(28.).on_click(
            self.cx,
            move |d, w, cx| {
                action(d, w, cx);
                cx.notify()
            },
        )
    }
    fn choice(&self, active: bool, label: impl AsRef<str>, action: impl Fn(&mut Desktop) + 'static) -> Button {
        self.button(format!("{}{}", if active { "✓ " } else { "" }, label.as_ref()), action)
    }
    fn note(&self, text: impl Into<SharedString>) -> Div {
        div().text_size(px(12.)).text_color(self.p.weak).child(text.into())
    }
}

pub struct Desktop {
    app: Studio,
    sheets: sheets::Sheets,
    focus: FocusHandle,
    _icon: taskbar::TaskbarIcon,
    logo: Arc<RenderImage>,
    viewer: Viewer,
    edit: Option<controls::Editor>,
    library: Option<Channel>,
    help: Option<String>,
    waiting: bool,
    stops: std::cell::RefCell<Vec<FocusHandle>>,
    thumbs: std::collections::HashMap<u64, Arc<RenderImage>>,
}
impl Desktop {
    pub fn new(app: Studio, w: &mut Window, cx: &mut Cx) -> Self {
        let focus = cx.focus_handle();
        w.focus(&focus, cx);
        let logo = viewer::render_image(crate::icon::window(), false);
        let mut icon = taskbar::TaskbarIcon::new(taskbar::window_handle(w));
        icon.set(Some(&logo));
        Self {
            app,
            sheets: Default::default(),
            focus,
            _icon: icon,
            logo,
            viewer: Viewer::default(),
            edit: None,
            library: None,
            help: None,
            waiting: false,
            stops: Default::default(),
            thumbs: Default::default(),
        }
    }
    fn open(&mut self) {
        match self.app.mode {
            Mode::Pack => self.app.pick_images(LoadTarget::Auto { single: false }),
            Mode::Batch | Mode::Atlas => {
                if let Some(paths) = rfd::FileDialog::new().add_filter("Textures", source::EXTENSIONS).pick_files() {
                    if self.app.mode == Mode::Atlas { self.sheets.add(paths) } else { self.app.batch_add(paths) }
                }
            }
        }
    }
    fn export(&mut self) {
        match self.app.mode {
            Mode::Pack => self.app.export(false),
            Mode::Batch => self.app.start_batch(),
            Mode::Atlas => self.sheets.export(),
        }
    }
    fn close(&mut self, w: &mut Window, cx: &mut Cx) {
        self.edit = None;
        self.library = None;
        self.help = None;
        self.app.dialog = None;
        self.app.settings_open = false;
        w.focus(&self.focus, cx);
    }
    fn modal(&self) -> bool {
        self.edit.is_some()
            || self.library.is_some()
            || self.help.is_some()
            || self.app.dialog.is_some()
            || self.app.settings_open
    }
    fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Cx) {
        let k = e.keystroke.key.as_str();
        if k == "escape" {
            self.close(w, cx)
        } else if self.modal() {
            if k == "enter" && self.edit.is_some() {
                self.apply(w, cx)
            }
        } else if e.keystroke.modifiers.control {
            match k {
                "o" => self.open(),
                "e" => self.export(),
                "s" if self.app.mode != Mode::Atlas => self.app.save_preset(),
                "z" if self.app.mode == Mode::Atlas => self.sheets.undo(),
                "y" if self.app.mode == Mode::Atlas => self.sheets.undo(),
                "z" if e.keystroke.modifiers.shift => self.app.redo(),
                "z" => self.app.undo(),
                "y" => self.app.redo(),
                "," => self.app.settings_open = true,
                "0" => self.viewer.fit(),
                _ => return,
            }
        } else if k == "f5" {
            if self.app.mode == Mode::Atlas { self.sheets.build() } else { self.app.reload_sources() }
        }
        cx.notify()
    }
    fn schedule(&mut self, cx: &mut Cx) {
        if self.waiting {
            return;
        }
        let a = &self.app;
        let busy = a.loading > 0 || a.exporting() || a.batch.run.is_some() || self.sheets.busy();
        if !busy
            && a.toasts.is_empty()
            && !matches!(a.updater.state(), anvil_update::State::Checking | anvil_update::State::Downloading { .. })
        {
            return;
        }
        self.waiting = true;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(if busy { 80 } else { 400 })).await;
            let _ = this.update(cx, |d, cx| {
                d.waiting = false;
                cx.notify()
            });
        })
        .detach();
    }
}

impl Render for Desktop {
    fn render(&mut self, w: &mut Window, cx: &mut Cx) -> impl IntoElement {
        self.app.tick();
        self.sheets.tick();
        self.schedule(cx);
        let p = kit(&self.app).palette(w);
        self.thumbs.retain(|id, _| self.app.slots.iter().flatten().any(|s| s.id == *id));
        for s in self.app.slots.iter().flatten() {
            self.thumbs.entry(s.id).or_insert_with(|| viewer::render_image(s.thumb.clone(), true));
        }
        let u = Controls { cx, p, id: Cell::new(0), stops: &self.stops };
        let a = &self.app;
        let mut root = col()
            .size_full()
            .bg(p.bg)
            .text_color(p.text)
            .text_size(px(14.))
            .p_2()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key));
        if self.modal() {
            return root.items_center().justify_center().child(self.dialog(&u)).into_any_element();
        }
        let mut top = row()
            .child(img(self.logo.clone()).size(px(28.)))
            .child(format!("Tetrachrome  {}  ", env!("CARGO_PKG_VERSION")));
        for (mode, label) in [
            (Mode::Pack, tr("Channels", "Каналы")),
            (Mode::Batch, tr("Batch", "Пакет")),
            (Mode::Atlas, tr("Atlas", "Атлас")),
        ] {
            top = top.child(u.choice(a.mode == mode, label, move |d| d.app.mode = mode));
        }
        top = top
            .child(u.button(tr("Open…", "Открыть…"), Self::open).disabled(a.mode == Mode::Atlas && self.sheets.busy()));
        if a.mode == Mode::Atlas {
            top = top
                .child(u.button(tr("Undo / redo", "Вернуть"), |d| d.sheets.undo()).disabled(!self.sheets.can_undo()));
        } else {
            top = top
                .child(u.button(tr("Undo", "Отменить"), |d| d.app.undo()).disabled(!a.can_undo()))
                .child(u.button(tr("Redo", "Повторить"), |d| d.app.redo()).disabled(!a.can_redo()))
        }
        top=top
            .child(div().flex_1())
            .child(u.button(tr("Settings","Настройки"),|d|d.app.settings_open=true))
            .child(u.button("ⓘ",|d|d.help=Some(tr("Drop textures onto channels or into the window. Ctrl+O open, Ctrl+E export, Ctrl+S save preset, F5 reload. Wheel to zoom, drag to pan.","Перетащите текстуры на каналы или в окно. Ctrl+O открыть, Ctrl+E экспорт, Ctrl+S сохранить пресет, F5 перечитать. Колесо — масштаб, перетаскивание — сдвиг.").into())));
        let mut body = div().flex().gap_2().flex_1().min_h_0();
        if a.mode != Mode::Atlas {
            body = body.child(self.presets(&u))
        }
        match a.mode {
            Mode::Pack => body = body.child(self.slots(&u)).child(self.output(&u)),
            Mode::Batch => body = body.child(self.batch(&u)).child(self.output(&u)),
            Mode::Atlas => body = self.sheets.view(body, &u, !a.library.is_empty()),
        }
        let mut foot = row();
        if a.loading > 0 {
            foot = foot.child(format!("{} {}", tr("Loading", "Загрузка"), a.loading))
        }
        if let Some(t) = a.toasts.last() {
            foot = foot.child(
                div()
                    .text_color(match t.kind {
                        ToastKind::Error => p.danger,
                        ToastKind::Warning => p.warning,
                        ToastKind::Success => p.success,
                        _ => p.text,
                    })
                    .child(t.text.clone()),
            );
            if let Some(path) = t.reveal.clone() {
                foot = foot.child(u.button(tr("Show", "Показать"), move |_| platform::reveal(&path)))
            }
        }
        if matches!(a.updater.state(), anvil_update::State::Available(_) | anvil_update::State::Ready { .. }) {
            foot = foot.child(u.button(tr("Update available", "Доступно обновление"), |d| {
                d.app.settings_open = true
            }))
        }
        root = root.child(top).child(body).child(foot);
        root.on_drop(cx.listener(|d, paths: &ExternalPaths, _, cx| {
            let files = paths.paths().to_vec();
            match d.app.mode {
                Mode::Pack => d.app.open_paths(files),
                Mode::Batch => d.app.batch_add(files),
                Mode::Atlas => d.sheets.add(files),
            }
            cx.notify()
        }))
        .into_any_element()
    }
}
