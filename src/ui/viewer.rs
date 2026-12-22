use super::*;
use image::RgbaImage;

pub(super) fn render_image(mut rgba: RgbaImage, checker: bool) -> Arc<RenderImage> {
    for (x, y, v) in rgba.enumerate_pixels_mut() {
        if checker && v[3] != 255 {
            let a = v[3] as u16;
            let bg = if (x / 12 + y / 12) % 2 == 0 { 42 } else { 58 };
            for c in &mut v.0[..3] {
                *c = ((*c as u16 * a + bg * (255 - a)) / 255) as u8
            }
            v[3] = 255;
        }
        v.0.swap(0, 2);
    }
    Arc::new(RenderImage::new([image::Frame::new(rgba)]))
}

#[derive(Default)]
pub(super) struct Viewer {
    cache: std::cell::RefCell<Option<(Arc<RgbaImage>, Arc<RenderImage>)>>,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    zoom: f32,
    pan: Point<Pixels>,
    drag: Option<Point<Pixels>>,
    pixel: Option<(u32, u32)>,
}
impl Viewer {
    pub fn fit(&mut self) {
        self.zoom = 1.;
        self.pan = Default::default();
        self.pixel = None
    }
    fn scale(&mut self, k: f32) {
        self.zoom = (self.zoom.max(1.) * k).clamp(1., 32.);
        if self.zoom == 1. {
            self.fit()
        }
    }
    fn coord(&self, pos: Point<Pixels>, (w, h): (u32, u32)) -> Option<(u32, u32)> {
        let b = self.bounds.get();
        if !b.contains(&pos) {
            return None;
        }
        let dx = (pos.x - b.origin.x) / b.size.width;
        let dy = (pos.y - b.origin.y) / b.size.height;
        Some(((dx * w as f32) as u32, (dy * h as f32) as u32)).filter(|&(x, y)| x < w && y < h)
    }
    fn image(&self, raw: &Arc<RgbaImage>) -> Arc<RenderImage> {
        let mut cache = self.cache.borrow_mut();
        if let Some((key, img)) = cache.as_ref()
            && Arc::ptr_eq(key, raw)
        {
            return img.clone();
        }
        let image = render_image((**raw).clone(), true);
        *cache = Some((raw.clone(), image.clone()));
        image
    }
}
impl Desktop {
    pub(super) fn preview(&self, u: &Controls) -> Div {
        let a = &self.app;
        let v = &self.viewer;
        let bar = row().child(u.segments(
            "inspect",
            tr("Preview channels", "Каналы просмотра"),
            a.view.mode,
            [
                (ViewMode::Rgba, "RGBA"),
                (ViewMode::Rgb, "RGB"),
                (ViewMode::Channel(Channel::R), "R"),
                (ViewMode::Channel(Channel::G), "G"),
                (ViewMode::Channel(Channel::B), "B"),
                (ViewMode::Channel(Channel::A), "A"),
            ],
            |d, m, _| d.app.view.mode = m,
        ));
        let width = u.output_width() - 32.;
        let height = (f32::from(u.viewport.height) - 490.).clamp(180., width);
        if a.target_size().is_none() {
            return col().child(bar).child(
                col()
                    .items_center()
                    .justify_center()
                    .h(px(height))
                    .flex_none()
                    .rounded_md()
                    .bg(u.p.card)
                    .child(u.note(tr(
                        "Open textures or drop them onto channels.",
                        "Откройте текстуры или перетащите их на каналы.",
                    )))
                    .child(u.button(tr("Open textures…", "Открыть текстуры…"), Desktop::open)),
            );
        }
        let Some(raw) = &a.preview.main else { return bar };
        let zoom = v.zoom.max(1.);
        let (w, h) = raw.dimensions();
        let factor = zoom * (width / w as f32).min(height / h as f32);
        let bounds = v.bounds.clone();
        let target = a.target_size().unwrap_or((w, h));
        let image = div()
            .absolute()
            .w(px(w as f32 * factor))
            .h(px(h as f32 * factor))
            .left(px((width - w as f32 * factor) / 2.) + v.pan.x)
            .top(px((height - h as f32 * factor) / 2.) + v.pan.y)
            .child(img(v.image(raw)).size_full())
            .child(canvas(move |b, _, _| bounds.set(b), |_, _, _, _| {}).absolute().inset_0());
        let area = div()
            .relative()
            .w(px(width))
            .h(px(height))
            .flex_none()
            .bg(kit(a).palette_dark(true).bg)
            .overflow_hidden()
            .child(image)
            .on_mouse_down(
                MouseButton::Left,
                u.cx.listener(|d, e: &MouseDownEvent, _, _| d.viewer.drag = Some(e.position)),
            )
            .on_mouse_up(MouseButton::Left, u.cx.listener(|d, _, _, _| d.viewer.drag = None))
            .on_mouse_up_out(MouseButton::Left, u.cx.listener(|d, _, _, _| d.viewer.drag = None))
            .on_mouse_move(u.cx.listener(move |d, e: &MouseMoveEvent, _, cx| {
                let v = &mut d.viewer;
                if let Some(last) = v.drag {
                    v.pan += e.position - last;
                    v.drag = Some(e.position)
                }
                v.pixel = v.coord(e.position, target);
                cx.notify();
            }))
            .on_scroll(u.cx.listener(|d, e: &ScrollEvent, _, cx| {
                d.viewer.scale(if e.delta.pixel_delta(px(16.)).y > px(0.) { 1.25 } else { 0.8 });
                cx.stop_propagation();
                cx.notify()
            }));
        let info = v
            .pixel
            .filter(|&(x, y)| x < target.0 && y < target.1)
            .and_then(|(x, y)| a.pixel_value(x, y).map(|c| format!("{x},{y}  RGBA {c:?}")))
            .unwrap_or_default();
        col()
            .child(bar)
            .child(area)
            .child(
                row()
                    .child(u.icon(Icon::Minus, tr("Zoom out", "Уменьшить"), |d| d.viewer.scale(0.8)))
                    .child(u.button(tr("Fit", "Вписать"), |d| d.viewer.fit()))
                    .child(u.icon(Icon::Plus, tr("Zoom in", "Увеличить"), |d| d.viewer.scale(1.25)))
                    .child(format!("{}×{}  {:.0}%", target.0, target.1, zoom * 100.)),
            )
            .child(u.note(info))
    }
}
