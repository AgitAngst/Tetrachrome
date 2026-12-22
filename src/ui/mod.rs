use crate::{
    app::{App as Studio, *},
    batch, lang,
    model::*,
    platform, source,
};
use anvil_gpui::{
    Button, Icon, IconButton, Kind, Lang, ListRow, Segmented, SegmentedOption, Switch, TabOption, Tabs, TextInput,
    ThemeChoice, Title, Toggle,
    bootstrap::KitSettings,
    gpui::{prelude::*, *},
    palette::Palette,
    taskbar,
};
use anvil_update::State as UpdateState;
use std::{
    cell::Cell,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};
mod controls;
mod preferences;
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
    viewport: Size<Pixels>,
}
impl Controls<'_, '_> {
    fn output_width(&self) -> f32 {
        (f32::from(self.viewport.width) * 0.31).clamp(352., 560.)
    }
    fn button(&self, label: impl Into<SharedString>, action: impl Fn(&mut Desktop) + 'static) -> Button {
        self.action(Kind::Secondary, label, move |d, _, _| action(d))
    }
    fn action(
        &self,
        kind: Kind,
        label: impl Into<SharedString>,
        action: impl Fn(&mut Desktop, &mut Window, &mut Cx) + 'static,
    ) -> Button {
        let (id, focus) = self.identity();
        Button::at(kind, self.p, id, label).focus(focus).min_height(28.).on_click(self.cx, move |d, w, cx| {
            action(d, w, cx);
            cx.notify()
        })
    }
    fn identity(&self) -> (ElementId, FocusHandle) {
        let i = self.id.get();
        self.id.set(i + 1);
        let mut stops = self.stops.borrow_mut();
        if stops.len() == i {
            stops.push(anvil_gpui::a11y::tab_stop_handle(self.cx))
        }
        (("command", i).into(), stops[i].clone())
    }
    fn icon(&self, icon: Icon, name: impl Into<SharedString>, action: impl Fn(&mut Desktop) + 'static) -> IconButton {
        let (id, focus) = self.identity();
        let name = name.into();
        IconButton::at(self.p, id, icon, name.clone()).tooltip(name).focus(focus).on_click(self.cx, move |d, _, cx| {
            action(d);
            cx.notify()
        })
    }
    fn switch(&self, value: bool, name: &'static str, action: impl Fn(&mut Desktop) + 'static) -> Switch {
        let (id, focus) = self.identity();
        Switch::at(self.p, id, name, value).label(name).focus(focus).on_click(self.cx, move |d, _, cx| {
            action(d);
            cx.notify()
        })
    }
    fn toggle(&self, value: bool, name: impl Into<SharedString>, action: impl Fn(&mut Desktop) + 'static) -> Toggle {
        let (id, focus) = self.identity();
        Toggle::at(self.p, id, name, value).focus(focus).on_click(self.cx, move |d, _, cx| {
            action(d);
            cx.notify()
        })
    }
    fn item(&self, active: bool, label: impl Into<SharedString>, action: impl Fn(&mut Desktop) + 'static) -> ListRow {
        let (id, focus) = self.identity();
        let text = label.into();
        ListRow::at(self.p, id, text.clone()).selected(active).tooltip(text).focus(focus).on_click(
            self.cx,
            move |d, _, cx| {
                action(d);
                cx.notify()
            },
        )
    }
    fn handles(&self, n: usize) -> Vec<FocusHandle> {
        (0..n).map(|_| self.identity().1).collect()
    }
    fn segments<T: Copy + PartialEq + 'static, const N: usize>(
        &self,
        id: &'static str,
        name: &'static str,
        current: T,
        options: [(T, &'static str); N],
        action: impl Fn(&mut Desktop, T, &mut Cx) + 'static,
    ) -> Segmented<T> {
        Segmented::new(
            self.p,
            id,
            name,
            options.into_iter().map(|(v, l)| SegmentedOption::new(v, l)).collect(),
            current,
        )
        .focus_handles(self.handles(N))
        .on_change(self.cx, move |d, v, _, cx| {
            action(d, v, cx);
            cx.notify()
        })
    }
    fn title(&self, label: impl Into<SharedString>) -> Title {
        Title::decorative(self.p, label)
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
    wake: Option<(Instant, Task<()>)>,
    update: UpdateState,
    restart_prompt: bool,
    explain: Option<&'static str>,
    advanced: bool,
    search: Option<Entity<TextInput>>,
    query: String,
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
        let weak = cx.weak_entity();
        w.on_window_should_close(cx, move |_, cx| {
            weak.update(cx, |d, cx| {
                if matches!(d.app.updates.client.state(), UpdateState::Downloading { .. }) {
                    d.app.toast(
                        ToastKind::Warning,
                        tr("Please wait until installation finishes.", "Дождитесь завершения установки.").into(),
                    );
                    cx.notify();
                    false
                } else {
                    true
                }
            })
            .unwrap_or(true)
        });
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
            wake: None,
            update: UpdateState::Idle,
            restart_prompt: false,
            explain: None,
            advanced: false,
            search: None,
            query: String::new(),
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
    fn find(&mut self, w: &mut Window, cx: &mut Cx) {
        let p = kit(&self.app).palette(w);
        let weak = cx.weak_entity();
        let focus = cx.focus_handle();
        w.focus(&focus, cx);
        let title = match self.app.mode {
            Mode::Pack => tr("Find preset", "Найти пресет"),
            Mode::Batch => tr("Find material", "Найти материал"),
            Mode::Atlas => tr("Find texture", "Найти текстуру"),
        };
        let input = TextInput::search(p, title, title, tr("Clear search", "Очистить поиск"), focus)
            .value(self.query.clone())
            .on_change(move |s, _, cx| {
                let _ = weak.update(cx, |d, cx| {
                    d.query = s.to_owned();
                    cx.notify()
                });
            });
        self.search = Some(cx.new(|_| input))
    }
    fn reset_search(&mut self, w: &mut Window, cx: &mut Cx) {
        self.query.clear();
        self.search = None;
        w.focus(&self.focus, cx);
    }
    fn export(&mut self) {
        match self.app.mode {
            Mode::Pack => self.app.export(false),
            Mode::Batch => self.app.start_batch(),
            Mode::Atlas => self.sheets.export(),
        }
    }
    fn close(&mut self, w: &mut Window, cx: &mut Cx) {
        self.restart_prompt = false;
        self.explain = None;
        self.edit = None;
        self.library = None;
        self.help = None;
        self.app.dialog = None;
        self.app.settings_open = false;
        w.focus(&self.focus, cx);
    }
    fn modal(&self) -> bool {
        self.restart_prompt
            || self.edit.is_some()
            || self.library.is_some()
            || self.help.is_some()
            || self.app.dialog.is_some()
            || self.app.settings_open
    }
    fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Cx) {
        let k = e.keystroke.key.as_str();
        if k == "escape" && !self.modal() && self.search.is_some() {
            self.reset_search(w, cx)
        } else if k == "escape" {
            self.close(w, cx)
        } else if self.modal() {
            if k == "enter" && self.edit.is_some() {
                self.apply(w, cx)
            }
        } else if e.keystroke.modifiers.control && k == "f" {
            self.find(w, cx)
        } else if self.search.as_ref().is_some_and(|s| s.read(cx).focus_handle().is_focused(w)) {
            return;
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
    fn working(&self) -> bool {
        let a = &self.app;
        a.loading > 0 || a.exporting() || a.batch.run.is_some() || self.sheets.busy()
    }
    fn schedule(&mut self, cx: &mut Cx) {
        let a = &self.app;
        let now = Instant::now();
        let deadline = if self.working() {
            Some(now + Duration::from_millis(80))
        } else if !a.toasts.is_empty() || matches!(self.update, UpdateState::Checking | UpdateState::Downloading { .. })
        {
            Some(now + Duration::from_millis(250))
        } else if matches!(self.update, UpdateState::Ready { .. }) {
            None
        } else {
            a.updates.next(&a.settings.common)
        };
        let Some(at) = deadline else {
            self.wake = None;
            return;
        };
        if self.wake.as_ref().is_some_and(|(pending, _)| *pending <= at) {
            return;
        }
        let delay = at.saturating_duration_since(now);
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update(cx, |d, cx| {
                d.wake = None;
                cx.notify()
            });
        });
        self.wake = Some((at, task));
    }
}

impl Render for Desktop {
    fn render(&mut self, w: &mut Window, cx: &mut Cx) -> impl IntoElement {
        self.app.tick();
        self.sheets.tick();
        self.update = self.app.updates.tick(&self.app.settings.common);
        self.schedule(cx);
        let p = kit(&self.app).palette(w);
        self.thumbs.retain(|id, _| self.app.slots.iter().flatten().any(|s| s.id == *id));
        for s in self.app.slots.iter().flatten() {
            self.thumbs.entry(s.id).or_insert_with(|| viewer::render_image(s.thumb.clone(), true));
        }
        let u = Controls { cx, p, id: Cell::new(0), stops: &self.stops, viewport: w.viewport_size() };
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
            .child(u.title("Tetrachrome"))
            .child(u.note(env!("CARGO_PKG_VERSION")))
            .child(div().w(px(12.)))
            .child(
                Tabs::new(
                    p,
                    "workspace",
                    tr("Workspace", "Режим"),
                    [tr("Channels", "Каналы"), tr("Batch", "Пакет"), tr("Atlas", "Атлас")]
                        .into_iter()
                        .map(TabOption::new)
                        .collect(),
                    a.mode as usize,
                )
                .focus_handles(u.handles(3))
                .on_select(cx, |d, i, w, cx| {
                    if d.search.is_some() {
                        d.reset_search(w, cx)
                    }
                    d.app.mode = [Mode::Pack, Mode::Batch, Mode::Atlas][i];
                    cx.notify()
                }),
            )
            .child(div().w(px(12.)));
        top = top
            .child(u.button(tr("Open…", "Открыть…"), Self::open).disabled(a.mode == Mode::Atlas && self.sheets.busy()));
        if a.mode == Mode::Atlas {
            top = top
                .child(u.button(tr("Undo / redo", "Вернуть"), |d| d.sheets.undo()).disabled(!self.sheets.can_undo()));
        } else {
            top = top
                .child(
                    u.icon(Icon::Undo, tr("Undo (Ctrl+Z)", "Отменить (Ctrl+Z)"), |d| d.app.undo())
                        .disabled(!a.can_undo()),
                )
                .child(
                    u.icon(Icon::Redo, tr("Redo (Ctrl+Y)", "Повторить (Ctrl+Y)"), |d| d.app.redo())
                        .disabled(!a.can_redo()),
                )
        }
        top=top
            .child(div().flex_1())
            .child(u.action(Kind::Ghost,tr("Find (Ctrl+F)","Поиск (Ctrl+F)"),Self::find))
            .child(u.action(Kind::Secondary,tr("Settings","Настройки"),|d,w,cx|{d.reset_search(w,cx);d.app.settings_open=true}))
            .child(u.icon(Icon::Info,tr("Shortcuts","Горячие клавиши"),|d|d.help=Some(tr("Drop textures onto channels or into the window. Ctrl+O open, Ctrl+E export, Ctrl+S save preset, F5 reload. Wheel to zoom, drag to pan.","Перетащите текстуры на каналы или в окно. Ctrl+O открыть, Ctrl+E экспорт, Ctrl+S сохранить пресет, F5 перечитать. Колесо — масштаб, перетаскивание — сдвиг.").into())));
        if let Some(search) = &self.search {
            top = top.child(div().w_full().flex().gap_2().child(div().flex_1().child(search.clone())).child(u.action(
                Kind::Ghost,
                tr("Close search", "Закрыть поиск"),
                Self::reset_search,
            )));
        }
        let mut body = div().flex().gap_2().flex_1().min_h_0();
        if a.mode != Mode::Atlas {
            body = body.child(self.presets(&u))
        }
        match a.mode {
            Mode::Pack => body = body.child(self.slots(&u)).child(self.output(&u)),
            Mode::Batch => body = body.child(self.batch(&u)).child(self.output(&u)),
            Mode::Atlas => body = self.sheets.view(body, &u, !a.library.is_empty(), &self.query.to_lowercase()),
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
        root = root.child(top).child(body).child(foot);
        if !a.updates.client.dismissed()
            && matches!(
                self.update,
                UpdateState::Available(_)
                    | UpdateState::Downloading { .. }
                    | UpdateState::Ready { .. }
                    | UpdateState::Failed { .. }
            )
        {
            root = root.child(self.update_bar(&u, false))
        }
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
