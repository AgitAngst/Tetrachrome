use super::*;
use crate::atlas::{self, Atlas, Options};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
};

enum Done {
    Preview(Arc<Atlas>),
    Saved(PathBuf),
}
struct Job {
    rx: Receiver<Result<Done, String>>,
    cancel: Arc<AtomicBool>,
}
#[derive(Default, Clone, Copy, PartialEq)]
enum Crop {
    #[default]
    Full,
    Area,
    Tile,
}
#[derive(Default)]
pub(super) struct Sheets {
    paths: Vec<PathBuf>,
    previous: Option<Vec<PathBuf>>,
    options: Options,
    result: Option<Arc<Atlas>>,
    job: Option<Job>,
    error: Option<String>,
    saved: Option<PathBuf>,
    selected: usize,
    map: usize,
    channel: Option<usize>,
    crop: Crop,
    picture: Option<Arc<RenderImage>>,
    bounds: Rc<Cell<Bounds<Pixels>>>,
}
impl Sheets {
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }
    fn reset(&mut self) {
        self.result = None;
        self.picture = None;
        self.saved = None;
        self.error = None;
        self.selected = 0;
        self.map = 0;
    }
    pub fn add(&mut self, paths: Vec<PathBuf>) {
        if self.busy() {
            return;
        }
        let mut next = self.paths.clone();
        next.extend(batch::expand(paths));
        next.sort();
        next.dedup();
        if next != self.paths {
            self.previous = Some(std::mem::replace(&mut self.paths, next));
            self.reset()
        }
    }
    pub fn can_undo(&self) -> bool {
        !self.busy() && self.previous.is_some()
    }
    pub fn undo(&mut self) {
        if self.can_undo()
            && let Some(prev) = &mut self.previous
        {
            std::mem::swap(prev, &mut self.paths);
            self.reset()
        }
    }
    fn start(&mut self, f: impl FnOnce(&AtomicBool) -> Result<Done, String> + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        self.job = Some(Job { rx, cancel: cancel.clone() });
        self.error = None;
        self.saved = None;
        std::thread::spawn(move || {
            let _ = tx.send(f(&cancel));
        });
    }
    pub fn build(&mut self) {
        if self.busy() || self.paths.is_empty() {
            return;
        }
        self.reset();
        let paths = self.paths.clone();
        let options = self.options;
        self.start(move |cancel| atlas::build(&paths, options, cancel).map(|a| Done::Preview(Arc::new(a))));
    }
    pub fn export(&mut self) {
        if self.busy() {
            return;
        }
        if let Some(a) = self.result.clone()
            && let Some(dir) = rfd::FileDialog::new().pick_folder()
        {
            self.start(move |cancel| a.export(&dir, cancel).map(Done::Saved));
        }
    }
    pub fn tick(&mut self) {
        let Some(job) = &self.job else { return };
        let result = match job.rx.try_recv() {
            Ok(done) => done,
            Err(TryRecvError::Empty) => return,
            Err(_) => Err(tr("Worker stopped", "Обработка прервана").into()),
        };
        self.job = None;
        match result {
            Ok(Done::Preview(a)) => {
                self.result = Some(a);
                self.draw()
            }
            Ok(Done::Saved(path)) => self.saved = Some(path),
            Err(e) => self.error = Some(e),
        }
    }
    fn rect(&self, a: &Atlas) -> [u32; 4] {
        let p = &a.plan;
        match self.crop {
            Crop::Full => [0, 0, p.size, p.size],
            Crop::Tile => p.tiles[self.selected].rect,
            Crop::Area => p.tiles.iter().fold([0; 4], |[_, _, w, h], t| {
                let [x, y, tw, th] = t.rect;
                [0, 0, w.max(x + tw + p.padding), h.max(y + th + p.padding)]
            }),
        }
    }
    fn draw(&mut self) {
        let Some(a) = &self.result else { return };
        let [x, y, w, h] = self.rect(a);
        let region = image::imageops::crop_imm(&a.layers[self.map], x, y, w, h);
        let k = (1024. / w.max(h) as f32).min(1.);
        let mut preview = image::imageops::resize(
            &*region,
            ((w as f32 * k) as u32).max(1),
            ((h as f32 * k) as u32).max(1),
            image::imageops::FilterType::Nearest,
        );
        if let Some(i) = self.channel {
            for v in preview.pixels_mut() {
                if i == 4 { v[3] = 255 } else { v.0 = [v[i], v[i], v[i], 255] }
            }
        }
        self.picture = Some(viewer::render_image(preview, true));
    }
    fn select(&mut self, i: usize) {
        self.selected = i;
        if self.crop == Crop::Tile {
            self.draw()
        }
    }
    fn hit(&mut self, pos: Point<Pixels>, double: bool) {
        let Some(a) = &self.result else { return };
        let b = self.bounds.get();
        let [left, top, w, h] = self.rect(a);
        let x = left + (((pos.x - b.origin.x) / b.size.width) * w as f32) as u32;
        let y = top + (((pos.y - b.origin.y) / b.size.height) * h as f32) as u32;
        if let Some(i) = a.plan.tiles.iter().position(|t| {
            let [l, t, w, h] = t.rect;
            (l..l + w).contains(&x) && (t..t + h).contains(&y)
        }) {
            self.selected = i;
            if double {
                self.crop = if self.crop == Crop::Tile { Crop::Full } else { Crop::Tile };
                self.draw()
            }
        }
    }
    fn preview(&self, a: &Atlas, u: &Controls) -> Div {
        let mut maps = row();
        for (i, name) in a.plan.maps.iter().enumerate() {
            maps = maps.child(u.choice(i == self.map, name, move |d| {
                d.sheets.map = i;
                d.sheets.draw()
            }));
        }
        let channels = u.segments(
            "sheet-channels",
            tr("Channels", "Каналы"),
            self.channel,
            [(None, "RGBA"), (Some(4), "RGB"), (Some(0), "R"), (Some(1), "G"), (Some(2), "B"), (Some(3), "A")],
            |d, ch, _| {
                d.sheets.channel = ch;
                d.sheets.draw()
            },
        );
        let crops = u.segments(
            "sheet-area",
            tr("View", "Вид"),
            self.crop,
            [
                (Crop::Full, tr("Full atlas", "Весь атлас")),
                (Crop::Area, tr("Area", "Область")),
                (Crop::Tile, tr("Tile", "Участок")),
            ],
            |d, mode, _| {
                d.sheets.crop = mode;
                d.sheets.draw()
            },
        );
        let [left, top, w, h] = self.rect(a);
        let k = ((f32::from(u.viewport.width) - 624.) / w as f32)
            .min((f32::from(u.viewport.height) - 340.).max(220.) / h as f32)
            .max(0.01);
        let t = &a.plan.tiles[self.selected];
        let [x, y, tw, th] = t.rect;
        let bounds = self.bounds.clone();
        let pic = div()
            .relative()
            .flex_none()
            .w(px(w as f32 * k))
            .h(px(h as f32 * k))
            .child(img(self.picture.as_ref().unwrap().clone()).size_full())
            .child(
                div()
                    .absolute()
                    .left(px((x - left) as f32 * k))
                    .top(px((y - top) as f32 * k))
                    .w(px(tw as f32 * k))
                    .h(px(th as f32 * k))
                    .border_2()
                    .border_color(u.p.accent),
            )
            .child(canvas(move |b, _, _| bounds.set(b), |_, _, _, _| {}).absolute().inset_0())
            .on_mouse_down(
                MouseButton::Left,
                u.cx.listener(|d, e: &MouseDownEvent, _, cx| {
                    d.sheets.hit(e.position, e.click_count == 2);
                    cx.notify()
                }),
            );
        let mut preview = col()
            .child(maps)
            .child(row().gap_2().child(channels).child(crops))
            .child(
                row()
                    .justify_center()
                    .flex_none()
                    .p_2()
                    .rounded_md()
                    .bg(anvil_gpui::bootstrap::KitSettings::of(u.cx).palette_dark(true).bg)
                    .child(pic),
            )
            .child(format!("{}   {tw}×{th}   ({x}, {y})", t.name));
        for map in &a.plan.maps {
            preview = preview.child(u.note(format!(
                "{map}: {}",
                t.files.get(map).map(String::as_str).unwrap_or(tr("default fill", "заливка"))
            )))
        }
        preview
    }
    pub fn view(&self, body: Div, u: &Controls, has_library: bool, query: &str) -> Div {
        let busy = self.busy();
        let mut files = panel("textures", u.p)
            .w(px(268.))
            .flex_none()
            .child(u.title(lang::count(self.paths.len(), ["texture", "textures"], ["текстура", "текстуры", "текстур"])))
            .child(
                row()
                    .child(
                        u.button(tr("Folder…", "Папка…"), |d| {
                            if let Some(path) = rfd::FileDialog::new().pick_folder() {
                                d.sheets.add(vec![path])
                            }
                        })
                        .disabled(busy),
                    )
                    .child(
                        u.button(tr("Clear", "Очистить"), |d| {
                            let s = &mut d.sheets;
                            s.previous = Some(std::mem::take(&mut s.paths));
                            s.reset()
                        })
                        .disabled(busy || self.paths.is_empty()),
                    ),
            );
        let mut found = false;
        for (i, path) in self.paths.iter().enumerate() {
            let name = source::display_name(path);
            if !name.to_lowercase().contains(query) {
                continue;
            }
            found = true;
            let tile = self
                .result
                .as_ref()
                .and_then(|a| a.plan.tiles.iter().position(|t| t.files.values().any(|f| *f == name)));
            files = files.child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .flex_none()
                    .child(
                        div().flex_1().min_w_0().child(
                            u.item(tile == Some(self.selected), name.clone(), move |d| {
                                if let Some(i) = tile {
                                    d.sheets.select(i)
                                }
                            })
                            .disabled(tile.is_none()),
                        ),
                    )
                    .child(
                        u.icon(Icon::Close, format!("{} {name}", tr("Remove", "Убрать")), move |d| {
                            let s = &mut d.sheets;
                            s.previous = Some(s.paths.clone());
                            s.paths.remove(i);
                            s.reset()
                        })
                        .disabled(busy),
                    ),
            );
        }
        if !query.is_empty() {
            files = files.child(u.note(if found {
                tr("All files are included in the atlas.", "В атлас входят все файлы.")
            } else {
                tr("No matching files", "Нет подходящих файлов")
            }))
        }
        let mut center = panel("sheet", u.p).flex_1();
        let mut side = panel("atlas-options", u.p).w(px(280.)).flex_none();
        let o = self.options;
        side=side.child(row().child(u.title(tr("Layout","Раскладка")))
            .child(u.icon(Icon::Info,tr("Atlas settings","Настройки атласа"),|d|d.help=Some(tr("Images: one tile per file. Materials: use Wood_Albedo, Wood_Normal, Wood_AO etc. The largest dimensions set the shared tile. Missing maps use a default fill. Padding repeats edge pixels. Fit allows downscaling.","Картинки: каждый файл занимает свой участок. Материалы: назовите карты Wood_Albedo, Wood_Normal, Wood_AO и т. д. Общий участок берёт максимальные размеры карт. Пропуски заполняются цветом. Поля повторяют крайние пиксели. Подгонка разрешает уменьшение.").into()))))
            .child(Segmented::new(u.p,"layout",tr("Layout","Раскладка"),[(false,tr("Images","Картинки")),(true,tr("Materials","Материалы"))].into_iter().map(|(v,s)|SegmentedOption::new(v,s).disabled(busy)).collect(),o.sets)
              .focus_handles(u.handles(2)).on_change(u.cx,|d,v,_,cx|{if d.sheets.options.sets!=v{d.sheets.options.sets=v;d.sheets.reset();cx.notify()}}));
        let limits = Segmented::new(
            u.p,
            "limits",
            tr("Maximum side", "Лимит стороны"),
            [512, 1024, 2048, 4096]
                .into_iter()
                .map(|v: u32| SegmentedOption::new(v, v.to_string()).disabled(busy))
                .collect(),
            o.limit,
        )
        .focus_handles(u.handles(4))
        .on_change(u.cx, |d, size, _, cx| {
            if d.sheets.options.limit == size {
                return;
            }
            d.sheets.options.limit = size;
            d.sheets.reset();
            cx.notify()
        });
        side = side
            .child(tr("Maximum side, px", "Лимит стороны, пикс."))
            .child(limits)
            .child(
                row()
                    .child(tr("Padding", "Отступ"))
                    .child(
                        u.icon(Icon::Minus, tr("Decrease padding", "Уменьшить отступ"), |d| {
                            d.sheets.options.padding -= 1;
                            d.sheets.reset()
                        })
                        .disabled(busy || o.padding <= 1),
                    )
                    .child(format!("{} px", o.padding))
                    .child(
                        u.icon(Icon::Plus, tr("Increase padding", "Увеличить отступ"), |d| {
                            d.sheets.options.padding += 1;
                            d.sheets.reset()
                        })
                        .disabled(busy || o.padding >= 32),
                    ),
            )
            .child(
                u.switch(o.fit, tr("Fit", "Подогнать"), |d| {
                    d.sheets.options.fit ^= true;
                    d.sheets.reset()
                })
                .disabled(busy),
            );
        if let Some(a) = &self.result {
            center = center.child(self.preview(a, u));
            let p = &a.plan;
            let area: u32 = p.tiles.iter().map(|t| t.rect[2] * t.rect[3]).sum();
            side = side
                .child(format!("{} × {}  ·  {} PNG", p.size, p.size, p.maps.len()))
                .child(format!("{} {:.1}%", tr("Usage", "Заполнение"), 100. * area as f64 / (p.size * p.size) as f64))
                .child(format!("{} {:.2}%", tr("Scale", "Масштаб"), 100. * p.scale));
            let missing = p.tiles.len() * p.maps.len() - p.tiles.iter().map(|t| t.files.len()).sum::<usize>();
            if missing > 0 {
                side = side.child(
                    div()
                        .text_color(u.p.warning)
                        .child(format!("{}: {missing}", tr("Default fills", "Заливки вместо карт"))),
                )
            }
        } else if !busy {
            center = center.child(u.title(tr("Atlas preview", "Предпросмотр атласа"))).child(tr(
                "Drop images here or open a folder. Preview before exporting.",
                "Перетащите текстуры сюда или откройте папку. Перед экспортом проверьте раскладку.",
            ));
            if self.paths.is_empty() {
                center = center.child(row().child(u.button(tr("Open textures…", "Открыть текстуры…"), Desktop::open)))
            }
            if has_library {
                center =
                    center.child(u.button(tr("Add from library", "Добавить из библиотеки"), |d| {
                        d.sheets.add(d.app.library.iter().map(|s| s.path.clone()).collect())
                    }))
            }
        }
        if let Some(job) = &self.job {
            let cancel = job.cancel.clone();
            side = side
                .child(tr("Processing…", "Обработка…"))
                .child(u.button(tr("Cancel", "Отмена"), move |_| cancel.store(true, Ordering::Relaxed)));
        } else {
            side = side.child(
                u.action(
                    if self.result.is_none() { Kind::Primary } else { Kind::Secondary },
                    tr("Preview", "Предпросмотр"),
                    |d, _, _| d.sheets.build(),
                )
                .disabled(self.paths.is_empty()),
            );
            if self.result.is_some() {
                side = side.child(u.action(
                    Kind::Primary,
                    tr("Export PNG + JSON…", "Экспорт PNG + JSON…"),
                    |d, _, _| d.sheets.export(),
                ));
            }
        }
        if let Some(e) = &self.error {
            side = side.child(div().text_color(u.p.danger).child(e.clone()))
        }
        if let Some(dir) = self.saved.clone() {
            side = side
                .child(u.note(dir.display().to_string()))
                .child(u.button(tr("Show folder", "Показать папку"), move |_| platform::reveal(&dir)))
        }
        body.child(files).child(center).child(side)
    }
}
