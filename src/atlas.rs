//! План и растеризация атласа. Места всех карт определяет один план.
use crate::{lang::russian, source};
use image::{RgbaImage, imageops};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

fn msg(en: &str, ru: &str) -> String {
    if russian() { ru } else { en }.to_owned()
}
#[derive(Clone, Copy)]
pub struct Options {
    pub sets: bool,
    pub limit: u32,
    pub padding: u32,
    pub fit: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self { sets: false, limit: 4096, padding: 8, fit: false }
    }
}
#[derive(Serialize, Debug)]
pub struct Tile {
    pub name: String,
    pub files: BTreeMap<String, String>,
    pub rect: [u32; 4],
    pub uv: [f32; 4],
}
#[derive(Serialize, Debug)]
pub struct Plan {
    pub size: u32,
    pub padding: u32,
    pub scale: f64,
    pub maps: Vec<String>,
    pub tiles: Vec<Tile>,
    coordinates: &'static str,
}
pub struct Atlas {
    pub plan: Plan,
    pub layers: Vec<RgbaImage>,
}
#[derive(Default)]
struct Input {
    width: u32,
    height: u32,
    files: BTreeMap<String, PathBuf>,
}
type Inputs = BTreeMap<String, Input>;

fn split(path: &Path, sets: bool) -> Result<(String, String), String> {
    let name = source::display_name(path);
    if !sets {
        return Ok((name, "atlas".into()));
    }
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
    let lower = stem.to_ascii_lowercase();
    for (map, aliases) in [
        ("albedo", "base_color|basecolor|base color|albedo|diffuse|color|alb"),
        ("normal", "normal_map|normalmap|normal|norm|nrm"),
        ("ao", "ambient_occlusion|ambientocclusion|occlusion|ao"),
        ("roughness", "roughness|rough"),
        ("smoothness", "smoothness|smooth|glossiness|gloss"),
        ("metallic", "metallic|metalness|metal|mtl"),
        ("height", "height|displacement"),
        ("emission", "emission|emissive"),
        ("detailmask", "detailmask|detail_mask"),
        ("maskmap", "maskmap|mask_map"),
        ("orm", "orm"),
        ("opacity", "opacity|alpha"),
    ] {
        for alias in aliases.split('|') {
            if let Some(prefix) = lower.strip_suffix(alias)
                && prefix.ends_with(['_', '-', ' ', '.'])
            {
                let base = stem[..prefix.len()].trim_end_matches(['_', '-', ' ', '.']);
                if !base.is_empty() {
                    return Ok((base.into(), map.into()));
                }
            }
        }
    }
    Err(format!(
        "{}: {name}",
        msg("Use Material_Map names, e.g. Rock_Albedo.png", "Укажите карту в имени, например Rock_Albedo.png")
    ))
}
fn check(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) { Err(msg("Cancelled", "Отменено")) } else { Ok(()) }
}
fn collect(paths: &[PathBuf], sets: bool, cancel: &AtomicBool) -> Result<Inputs, String> {
    let mut inputs = Inputs::new();
    for path in paths {
        check(cancel)?;
        let (name, map) = split(path, sets)?;
        let input = inputs.entry(name.clone()).or_default();
        if let Some(previous) = input.files.insert(map.clone(), path.clone()) {
            return Err(format!(
                "{} {name}/{map}: {} / {}",
                msg("Duplicate", "Повтор"),
                previous.display(),
                path.display()
            ));
        }
        let (w, h) = image::ImageReader::open(path)
            .and_then(|r| r.with_guessed_format())
            .map_err(|e| format!("{}: {e}", path.display()))?
            .into_dimensions()
            .map_err(|e| format!("{}: {e}", path.display()))?;
        if w == 0 || h == 0 || w.max(h) > crate::model::MAX_SIZE {
            return Err(format!("{}: {w}×{h}, max {}", path.display(), crate::model::MAX_SIZE));
        }
        input.width = input.width.max(w);
        input.height = input.height.max(h);
    }
    if inputs.is_empty() {
        return Err(msg("Add images first", "Сначала добавьте изображения"));
    }
    Ok(inputs)
}
fn layout(inputs: &Inputs, o: Options, scale: f64) -> Option<Plan> {
    let dim = |x: u32| ((x as f64 * scale).ceil() as u32).max(1);
    let mut items: Vec<_> = inputs.iter().map(|(name, i)| (name, dim(i.width), dim(i.height))).collect();
    items.sort_by_key(|&(_, w, h)| std::cmp::Reverse((h, w)));
    let p = o.padding;
    let mut size = 32;
    'sheet: while size <= o.limit {
        let (mut x, mut y, mut row) = (0, 0, 0);
        let mut tiles = Vec::new();
        for &(name, w, h) in &items {
            let (width, height) = (w + 2 * p, h + 2 * p);
            if x + width > size {
                x = 0;
                y += row;
                row = 0
            }
            if width > size || y + height > size {
                size *= 2;
                continue 'sheet;
            }
            let (left, top) = (x + p, y + p);
            tiles.push(Tile {
                name: name.clone(),
                rect: [left, top, w, h],
                uv: [left, size - top - h, left + w, size - top].map(|n| n as f32 / size as f32),
                files: inputs[name].files.iter().map(|(k, f)| (k.clone(), source::display_name(f))).collect(),
            });
            x += width;
            row = row.max(height);
        }
        let maps = inputs.values().flat_map(|i| i.files.keys().cloned()).collect::<BTreeSet<_>>().into_iter().collect();
        return Some(Plan {
            size,
            padding: p,
            scale,
            maps,
            tiles,
            coordinates: "rect: x,y,width,height from top left; uv: uMin,vMin,uMax,vMax from bottom left; excludes padding",
        });
    }
    None
}
fn plan(inputs: &Inputs, o: Options) -> Result<Plan, String> {
    if !(1..=32).contains(&o.padding) || ![512, 1024, 2048, 4096].contains(&o.limit) {
        return Err(msg("Invalid atlas settings", "Недопустимые параметры атласа"));
    }
    if let Some(plan) = layout(inputs, o, 1.) {
        return Ok(plan);
    }
    if !o.fit {
        return Err(msg(
            "Does not fit. Raise the limit, reduce padding or enable Fit.",
            "Нет места. Увеличьте лимит, уменьшите поля или включите подгонку.",
        ));
    }
    let (mut lo, mut hi) = (0., 1.);
    let mut best = None;
    for _ in 0..20 {
        let scale = (lo + hi) / 2.;
        if let Some(plan) = layout(inputs, o, scale) {
            lo = scale;
            best = Some(plan)
        } else {
            hi = scale
        }
    }
    best.ok_or_else(|| {
        msg(
            "Padding alone exceeds the limit. Reduce padding or remove files.",
            "Поля не помещаются. Уменьшите отступ или уберите часть файлов.",
        )
    })
}
fn blit(out: &mut RgbaImage, src: &RgbaImage, [x, y, w, h]: [u32; 4], p: u32) {
    for dy in 0..h + 2 * p {
        let sy = dy.saturating_sub(p).min(h - 1);
        for dx in 0..w + 2 * p {
            let sx = dx.saturating_sub(p).min(w - 1);
            out.put_pixel(x - p + dx, y - p + dy, *src.get_pixel(sx, sy));
        }
    }
}
pub fn build(paths: &[PathBuf], o: Options, cancel: &AtomicBool) -> Result<Atlas, String> {
    let inputs = collect(paths, o.sets, cancel)?;
    let plan = plan(&inputs, o)?;
    let size = plan.size;
    if size as u64 * size as u64 * 4 * plan.maps.len() as u64 > 384 * 1024 * 1024 {
        return Err(msg(
            "Over 384 MiB of maps. Reduce size or map count.",
            "Карты занимают больше 384 МиБ. Уменьшите размер или число карт.",
        ));
    }
    let mut layers = Vec::new();
    for map in &plan.maps {
        check(cancel)?;
        let mut out = RgbaImage::new(size, size);
        for t in &plan.tiles {
            check(cancel)?;
            let [_, _, w, h] = t.rect;
            let pixels = if let Some(path) = inputs[&t.name].files.get(map) {
                let original = source::decode(path)?.into_rgba8();
                if original.dimensions() == (w, h) {
                    original
                } else {
                    imageops::resize(&original, w, h, imageops::FilterType::Triangle)
                }
            } else {
                let color = match map.as_str() {
                    "normal" => [128, 128, 255, 255],
                    "albedo" | "ao" | "roughness" | "opacity" => [255; 4],
                    _ => [0, 0, 0, 255],
                };
                RgbaImage::from_pixel(w, h, image::Rgba(color))
            };
            blit(&mut out, &pixels, t.rect, plan.padding);
        }
        layers.push(out);
    }
    check(cancel)?;
    Ok(Atlas { plan, layers })
}
impl Atlas {
    pub fn export(&self, dir: &Path, cancel: &AtomicBool) -> Result<PathBuf, String> {
        check(cancel)?;
        let dest = (0..10000)
            .map(|i| dir.join(if i == 0 { "Atlas".into() } else { format!("Atlas_{i}") }))
            .find(|p| !p.exists())
            .ok_or_else(|| msg("No free folder name", "Нет свободного имени папки"))?;
        std::fs::create_dir(&dest).map_err(|e| e.to_string())?;
        self.write_files(&dest, cancel)?;
        Ok(dest)
    }
    fn write_files(&self, dest: &Path, cancel: &AtomicBool) -> Result<(), String> {
        use std::io::{BufWriter, Write};
        let mut created = Vec::new();
        let mut create = |name: &str| -> Result<_, String> {
            let path = dest.join(name);
            let file = std::fs::File::create_new(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            created.push(path);
            Ok(BufWriter::new(file))
        };
        let result = (|| {
            for (name, image) in self.plan.maps.iter().zip(&self.layers) {
                check(cancel)?;
                let mut file = create(&format!("{name}.png"))?;
                image.write_to(&mut file, image::ImageFormat::Png).map_err(|e| e.to_string())?;
                file.flush().map_err(|e| e.to_string())?;
            }
            check(cancel)?;
            let json = serde_json::to_vec_pretty(&self.plan).map_err(|e| e.to_string())?;
            let mut file = create("atlas.json")?;
            file.write_all(&json).and_then(|_| file.flush()).map_err(|e| e.to_string())?;
            check(cancel)
        })();
        if let Err(e) = result {
            for path in created {
                let _ = std::fs::remove_file(path);
            }
            std::fs::remove_dir(dest).map_err(|err| format!("{e}: {}: {err}", dest.display()))?;
            return Err(e);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;
    fn input(w: u32, h: u32) -> Input {
        Input { width: w, height: h, ..Default::default() }
    }
    #[test]
    fn fitting_is_explicit_and_padding_is_fixed() {
        let inputs = BTreeMap::from([("A".into(), input(512, 256)), ("B".into(), input(512, 256))]);
        let mut o = Options { limit: 512, ..Default::default() };
        assert!(plan(&inputs, o).is_err());
        o.fit = true;
        let p = plan(&inputs, o).unwrap();
        assert_eq!(p.size, 512);
        assert_eq!(p.tiles[0].rect, [8, 8, 480, 240]);
        assert_eq!(p.tiles[1].rect, [8, 264, 480, 240]);
        assert_eq!(p.tiles[1].uv, [8., 8., 488., 248.].map(|n| n / 512.));
        assert_eq!(p.scale, 0.9375);
    }
    #[test]
    fn impossible_even_at_minimum_scale() {
        let inputs = (0..64).map(|i| (i.to_string(), input(1, 1))).collect();
        assert!(plan(&inputs, Options { limit: 512, padding: 32, fit: true, sets: false }).is_err())
    }
    #[test]
    fn edge_extrusion_preserves_transparent_rgb() {
        let src = RgbaImage::from_fn(2, 2, |x, y| Rgba([25, x as u8, y as u8, 0]));
        let mut dst = RgbaImage::new(8, 8);
        blit(&mut dst, &src, [3, 3, 2, 2], 2);
        for (x, y) in [(1, 1), (6, 6), (6, 1), (1, 6)] {
            assert_eq!(dst.get_pixel(x, y), src.get_pixel(x / 6, y / 6))
        }
        assert_eq!(dst.get_pixel(0, 0).0, [0; 4]);
    }
    #[test]
    fn suffixes_and_raw_images() {
        let path = Path::new("Wall_03_Base_Color.PNG");
        assert_eq!(split(path, true).unwrap(), ("Wall_03".into(), "albedo".into()));
        assert_eq!(split(path, false).unwrap(), ("Wall_03_Base_Color.PNG".into(), "atlas".into()));
        assert!(split(Path::new("unknown.png"), true).is_err());
    }
    #[test]
    fn export_uses_preview_and_never_overwrites() {
        let dir = std::env::temp_dir().join(format!("tetrachrome-atlas-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let paths = ["Wall_Albedo.png", "Wall_Normal.png", "Tree_Albedo.png"].map(|s| dir.join(s));
        for (i, path) in paths.iter().enumerate() {
            RgbaImage::from_pixel(2 + i as u32, 2, Rgba([20 + i as u8, 30, 40, 60])).save(path).unwrap();
        }
        let cancel = AtomicBool::new(false);
        let o = Options { sets: true, padding: 1, ..Default::default() };
        assert!(build(&[paths[0].clone(), paths[0].clone()], o, &cancel).is_err());
        let a = build(&paths, o, &cancel).unwrap();
        let wall = a.plan.tiles.iter().find(|t| t.name == "Wall").unwrap();
        let [x, y, w, _] = wall.rect;
        assert_eq!(w, 3);
        assert_eq!(a.layers[0].get_pixel(x, y)[0], 20);
        assert_eq!(a.layers[1].get_pixel(x, y)[0], 21);
        let tree = a.plan.tiles.iter().find(|t| t.name == "Tree").unwrap();
        assert_eq!(a.layers[1].get_pixel(tree.rect[0], tree.rect[1]).0, [128, 128, 255, 255]);
        let out = a.export(&dir, &cancel).unwrap();
        let conflict = dir.join("conflict");
        std::fs::create_dir(&conflict).unwrap();
        std::fs::write(conflict.join("normal.png"), b"original").unwrap();
        assert!(a.write_files(&conflict, &cancel).is_err());
        assert!(!conflict.join("albedo.png").exists());
        assert_eq!(std::fs::read(conflict.join("normal.png")).unwrap(), b"original");
        assert_ne!(out, a.export(&dir, &cancel).unwrap());
        let manifest: serde_json::Value =
            serde_json::from_slice(&std::fs::read(out.join("atlas.json")).unwrap()).unwrap();
        assert_eq!(manifest, serde_json::to_value(&a.plan).unwrap());
        assert_eq!(image::open(out.join("normal.png")).unwrap().to_rgba8(), a.layers[1]);
        let raw = build(&paths, Options::default(), &cancel).unwrap();
        assert_eq!(raw.layers.len(), 1);
        assert_eq!(raw.plan.tiles.len(), 3);
        cancel.store(true, Ordering::Relaxed);
        assert!(a.export(&dir, &cancel).is_err());
        assert!(!dir.join("Atlas_2").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
