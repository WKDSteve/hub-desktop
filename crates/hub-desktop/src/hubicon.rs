//! The hub's mark in the colours of the installed apps, drawn by the hub itself for its links
//! (`linkicon.rs`): one node per installed app, in the colour of that app.
//!
//! The colours come from `assets/icons/hub-colors.json`, the one table the page reads as well
//! (`ui/src/lib/hubmark.ts`). The drawing is that of the app-icons tool (`hub()` in
//! `TOOLS/scripts/app-icons/icons.mjs` of the tasks vault): the window, the bar, a spoke and a node
//! per app on a ring, the white centre; the simplified design up to 32 px, the full one above. The
//! one thing left out is the word `desktop` in the bar of the full design: the hub draws no text.
//!
//! An [`ico`] holds one uncompressed 32-bit bitmap per size of [`ICO_SIZES`] (Windows reads those
//! at every size), so no image crate is needed.

use std::sync::OnceLock;

use serde::Deserialize;

use crate::linkicon::MOST_SPOKES;

/// The table, as the page reads it.
const TABLE: &str = include_str!("../../../assets/icons/hub-colors.json");

/// The sizes of an icon file, those of the icons of the program.
pub const ICO_SIZES: [u32; 9] = [16, 20, 24, 32, 40, 48, 64, 128, 256];

/// Up to this size the simplified design (thicker bar and spokes, bigger nodes).
const SMALL_MAX: u32 = 32;

/// Samples per pixel along each side: 16 in all, for smooth edges.
const SAMPLES: u32 = 4;

/// An opaque colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    /// `#rrggbb` (either case); anything else is no colour.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let hex = text.strip_prefix('#')?;
        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let byte = |at: usize| u8::from_str_radix(hex.get(at..at + 2)?, 16).ok();
        Some(Self(byte(0)?, byte(2)?, byte(4)?))
    }
}

#[derive(Debug, Deserialize)]
struct RawTable {
    schema: String,
    body: String,
    bar: String,
    centre: String,
    other: String,
    apps: Vec<RawApp>,
}

#[derive(Debug, Deserialize)]
struct RawApp {
    id: String,
    color: String,
}

/// The colours of the mark.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Colors {
    pub body: Rgb,
    pub bar: Rgb,
    pub centre: Rgb,
    /// The colour of an app the table does not know.
    pub other: Rgb,
    /// The apps in the order of their nodes, with their colours.
    pub apps: Vec<(String, Rgb)>,
}

impl Colors {
    /// The table from its text; `None` when it is not one of schema `hub-colors/1` or a colour is
    /// none.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let raw: RawTable = serde_json::from_str(text).ok()?;
        if raw.schema != "hub-colors/1" {
            return None;
        }
        let apps = raw
            .apps
            .into_iter()
            .map(|a| Some((a.id, Rgb::parse(&a.color)?)))
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            body: Rgb::parse(&raw.body)?,
            bar: Rgb::parse(&raw.bar)?,
            centre: Rgb::parse(&raw.centre)?,
            other: Rgb::parse(&raw.other)?,
            apps,
        })
    }

    /// The table built into the hub; `None` only when it is broken (a test holds it whole).
    #[must_use]
    pub fn built_in() -> Option<&'static Self> {
        static TABLE_OF_THE_HUB: OnceLock<Option<Colors>> = OnceLock::new();
        TABLE_OF_THE_HUB.get_or_init(|| Self::parse(TABLE)).as_ref()
    }

    /// The installed apps `installed` in the order of their nodes: that of the table, an app it
    /// does not know after them; each app once, at most [`MOST_SPOKES`].
    #[must_use]
    pub fn ordered<S: AsRef<str>>(&self, installed: &[S]) -> Vec<String> {
        let mut known: Vec<usize> = Vec::new();
        let mut unknown: Vec<&str> = Vec::new();
        for id in installed {
            let id = id.as_ref();
            match self.apps.iter().position(|(a, _)| a == id) {
                Some(at) if !known.contains(&at) => known.push(at),
                Some(_) => {}
                None if !unknown.contains(&id) => unknown.push(id),
                None => {}
            }
        }
        known.sort_unstable();
        known
            .into_iter()
            .filter_map(|at| self.apps.get(at).map(|(id, _)| id.as_str()))
            .chain(unknown)
            .take(MOST_SPOKES)
            .map(str::to_owned)
            .collect()
    }

    /// The colour of the app `id`: its own, [`Colors::other`] for an app the table does not know.
    #[must_use]
    pub fn of(&self, id: &str) -> Rgb {
        self.apps
            .iter()
            .find(|(a, _)| a == id)
            .map_or(self.other, |(_, c)| *c)
    }

    /// The nodes for the installed apps `installed`, in the order of [`Colors::ordered`].
    #[must_use]
    pub fn nodes<S: AsRef<str>>(&self, installed: &[S]) -> Vec<Rgb> {
        self.ordered(installed)
            .iter()
            .map(|id| self.of(id))
            .collect()
    }
}

/// The measures of one design, in the units of the 64 × 64 drawing.
struct Design {
    bar_height: f64,
    ring: f64,
    spoke_width: f64,
    node: f64,
    centre: f64,
}

const CENTRE_Y: f64 = 40.0;

fn design(spokes: usize, small: bool) -> Design {
    // The nodes shrink with their number, so that ten still do not touch.
    let node = match (spokes, small) {
        (0..=5, true) => 6.0,
        (0..=5, false) => 4.5,
        (6..=7, true) => 5.0,
        (6..=7, false) => 4.0,
        (_, true) => 4.0,
        (_, false) => 3.4,
    };
    if small {
        Design {
            bar_height: 14.0,
            ring: 18.0,
            spoke_width: 3.0,
            node,
            centre: 6.0,
        }
    } else {
        Design {
            bar_height: 16.0,
            ring: 16.0,
            spoke_width: 2.5,
            node,
            centre: 5.5,
        }
    }
}

/// Where the node `i` of `spokes` sits, rounded to a tenth as the tool writes it.
#[allow(clippy::cast_precision_loss)]
fn node_at(i: usize, spokes: usize, ring: f64) -> (f64, f64) {
    let angle =
        -std::f64::consts::FRAC_PI_2 + (i as f64) * 2.0 * std::f64::consts::PI / (spokes as f64);
    let tenth = |v: f64| (v * 10.0).round() / 10.0;
    (
        tenth(32.0 + ring * angle.cos()),
        tenth(CENTRE_Y + ring * 0.92 * angle.sin()),
    )
}

fn inside_window(x: f64, y: f64) -> bool {
    const R: f64 = 12.0;
    if !(0.0..64.0).contains(&x) || !(0.0..64.0).contains(&y) {
        return false;
    }
    let cx = x.clamp(R, 64.0 - R);
    let cy = y.clamp(R, 64.0 - R);
    (x - cx).powi(2) + (y - cy).powi(2) <= R * R
}

/// Whether (x, y) lies on the spoke from the centre to `to`, `width` wide, with square-cut ends.
fn on_spoke(x: f64, y: f64, to: (f64, f64), width: f64) -> bool {
    let (dx, dy) = (to.0 - 32.0, to.1 - CENTRE_Y);
    let length = dx.hypot(dy);
    if length == 0.0 {
        return false;
    }
    let along = ((x - 32.0) * dx + (y - CENTRE_Y) * dy) / length;
    let across = ((x - 32.0) * dy - (y - CENTRE_Y) * dx).abs() / length;
    (0.0..=length).contains(&along) && across <= width / 2.0
}

/// The colour at (x, y) of the drawing, `None` outside the window.
fn paint(x: f64, y: f64, colors: &Colors, nodes: &[(f64, f64, Rgb)], d: &Design) -> Option<Rgb> {
    if !inside_window(x, y) {
        return None;
    }
    if (x - 32.0).hypot(y - CENTRE_Y) <= d.centre {
        return Some(colors.centre);
    }
    // Last drawn first: the nodes lie over the spokes, the spokes over the window and its bar.
    if let Some(&(_, _, c)) = nodes
        .iter()
        .rev()
        .find(|(nx, ny, _)| (x - nx).hypot(y - ny) <= d.node)
    {
        return Some(c);
    }
    if y < d.bar_height
        || nodes
            .iter()
            .any(|&(nx, ny, _)| on_spoke(x, y, (nx, ny), d.spoke_width))
    {
        return Some(colors.bar);
    }
    Some(colors.body)
}

/// The mark with a node per colour of `nodes`, `size` × `size` pixels, as RGBA rows from the top
/// (not premultiplied). No node: the plain window with its centre.
#[must_use]
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
pub fn render(colors: &Colors, nodes: &[Rgb], size: u32) -> Vec<u8> {
    let d = design(nodes.len(), size <= SMALL_MAX);
    let placed: Vec<(f64, f64, Rgb)> = nodes
        .iter()
        .enumerate()
        .map(|(i, &c)| {
            let (x, y) = node_at(i, nodes.len(), d.ring);
            (x, y, c)
        })
        .collect();
    let scale = 64.0 / f64::from(size);
    let all = f64::from(SAMPLES * SAMPLES);
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for py in 0..size {
        for px in 0..size {
            let (mut r, mut g, mut b, mut hits) = (0.0, 0.0, 0.0, 0.0);
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let x = (f64::from(px) + (f64::from(sx) + 0.5) / f64::from(SAMPLES)) * scale;
                    let y = (f64::from(py) + (f64::from(sy) + 0.5) / f64::from(SAMPLES)) * scale;
                    if let Some(Rgb(cr, cg, cb)) = paint(x, y, colors, &placed, &d) {
                        r += f64::from(cr);
                        g += f64::from(cg);
                        b += f64::from(cb);
                        hits += 1.0;
                    }
                }
            }
            if hits == 0.0 {
                out.extend_from_slice(&[0, 0, 0, 0]);
            } else {
                let mean = |v: f64| (v / hits).round().clamp(0.0, 255.0) as u8;
                let alpha = (hits / all * 255.0).round().clamp(0.0, 255.0) as u8;
                out.extend_from_slice(&[mean(r), mean(g), mean(b), alpha]);
            }
        }
    }
    out
}

/// An icon file (`.ico`) of the mark with a node per colour of `nodes`, one bitmap per size of
/// [`ICO_SIZES`].
#[must_use]
#[allow(clippy::cast_possible_truncation)]
pub fn ico(colors: &Colors, nodes: &[Rgb]) -> Vec<u8> {
    let images: Vec<(u32, Vec<u8>)> = ICO_SIZES
        .iter()
        .map(|&size| (size, bitmap(size, &render(colors, nodes, size))))
        .collect();
    let count = images.len() as u16;
    let mut out = Vec::new();
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    let mut offset = 6 + 16 * u32::from(count);
    for (size, data) in &images {
        // 256 is written as 0: the field is one byte.
        let side = if *size >= 256 { 0 } else { *size as u8 };
        out.extend_from_slice(&[side, side, 0, 0]);
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += data.len() as u32;
    }
    for (_, data) in images {
        out.extend_from_slice(&data);
    }
    out
}

/// One image of an icon file: the bitmap header (twice the height: the colours and the mask), the
/// pixels as BGRA rows from the bottom, then a mask of zeros (the alpha says what is seen).
#[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
fn bitmap(size: u32, rgba: &[u8]) -> Vec<u8> {
    let mask_row = size.div_ceil(32) * 4;
    let pixels = size * size * 4;
    let mut out = Vec::with_capacity((40 + pixels + mask_row * size) as usize);
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(size as i32).to_le_bytes());
    out.extend_from_slice(&((size * 2) as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(pixels + mask_row * size).to_le_bytes());
    out.extend_from_slice(&[0; 16]);
    let row = (size * 4) as usize;
    for line in rgba.chunks_exact(row).rev() {
        for &[r, g, b, a] in line.as_chunks::<4>().0 {
            out.extend_from_slice(&[b, g, r, a]);
        }
    }
    out.resize(out.len() + (mask_row * size) as usize, 0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> &'static Colors {
        Colors::built_in().expect("the table of the hub is whole")
    }

    fn pixel(rgba: &[u8], size: u32, x: f64, y: f64) -> [u8; 4] {
        // (x, y) in the units of the drawing.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let (px, py) = (
            (x * f64::from(size) / 64.0) as usize,
            (y * f64::from(size) / 64.0) as usize,
        );
        let at = (py * size as usize + px) * 4;
        [rgba[at], rgba[at + 1], rgba[at + 2], rgba[at + 3]]
    }

    #[test]
    fn a_colour_is_six_hex_digits() {
        assert_eq!(Rgb::parse("#5DCAA5"), Some(Rgb(0x5d, 0xca, 0xa5)));
        assert_eq!(Rgb::parse("#5dcaa5"), Some(Rgb(0x5d, 0xca, 0xa5)));
        for no in [
            "5DCAA5",
            "#5DC",
            "#5DCAA5FF",
            "#GGGGGG",
            "#5DCAA",
            "",
            "#é1234",
        ] {
            assert_eq!(Rgb::parse(no), None, "{no}");
        }
    }

    #[test]
    fn a_table_of_another_schema_or_with_a_broken_colour_is_none() {
        let good = TABLE;
        assert!(Colors::parse(good).is_some());
        assert!(Colors::parse(&good.replace("hub-colors/1", "hub-colors/2")).is_none());
        assert!(Colors::parse(&good.replace("#5DCAA5", "#5DCAA")).is_none());
        assert!(Colors::parse("{}").is_none());
    }

    #[test]
    fn the_nodes_follow_the_order_of_the_table_each_app_once_and_at_most_ten() {
        let t = table();
        let color = |id: &str| t.apps.iter().find(|(a, _)| a == id).map(|(_, c)| *c);
        assert_eq!(
            t.nodes(&["testing", "tasks", "takt"]),
            [color("tasks"), color("testing"), color("takt")].map(Option::unwrap)
        );
        assert_eq!(t.nodes(&["rules", "rules"]), [color("rules").unwrap()]);
        // An app the table does not know gets the other colour, after the known ones.
        assert_eq!(t.nodes(&["new-app", "ai"]), [color("ai").unwrap(), t.other]);
        let many: Vec<String> = (0..14).map(|i| format!("app{i}")).collect();
        assert_eq!(t.nodes(&many).len(), MOST_SPOKES);
        assert!(t.nodes::<&str>(&[]).is_empty());
    }

    /// The table names every app of the catalog, in its order: a new app gets its colour with its
    /// entry (and the page reads the same file).
    #[test]
    fn the_table_has_the_apps_of_the_catalog_in_their_order() {
        let ids: Vec<&str> = table().apps.iter().map(|(id, _)| id.as_str()).collect();
        let catalog: Vec<&str> = crate::catalog::CATALOG.iter().map(|e| e.id).collect();
        assert_eq!(ids, catalog);
    }

    #[test]
    fn every_app_has_a_colour_of_its_own() {
        let t = table();
        for (i, (_, a)) in t.apps.iter().enumerate() {
            for (_, b) in &t.apps[i + 1..] {
                assert_ne!(a, b);
            }
            assert_ne!(*a, t.other);
        }
    }

    #[test]
    fn the_nodes_sit_where_the_tool_draws_them() {
        // From hub-desktop-3-small.svg of the tool.
        assert_eq!(node_at(0, 3, 18.0), (32.0, 23.4));
        assert_eq!(node_at(1, 3, 18.0), (47.6, 48.3));
        assert_eq!(node_at(2, 3, 18.0), (16.4, 48.3));
    }

    #[test]
    fn the_mark_has_the_colour_of_each_app_on_its_node_and_the_window_around() {
        let t = table();
        let nodes = t.nodes(&["tasks", "pult", "streamtap"]);
        for size in [32, 48, 256] {
            let rgba = render(t, &nodes, size);
            assert_eq!(rgba.len(), (size * size * 4) as usize);
            let d = design(3, size <= SMALL_MAX);
            for (i, &Rgb(r, g, b)) in nodes.iter().enumerate() {
                let (x, y) = node_at(i, 3, d.ring);
                assert_eq!(
                    pixel(&rgba, size, x, y),
                    [r, g, b, 255],
                    "node {i} at {size}"
                );
            }
            let Rgb(r, g, b) = t.centre;
            assert_eq!(pixel(&rgba, size, 32.0, CENTRE_Y), [r, g, b, 255]);
            let Rgb(r, g, b) = t.bar;
            assert_eq!(pixel(&rgba, size, 32.0, 6.0), [r, g, b, 255]);
            let Rgb(r, g, b) = t.body;
            assert_eq!(pixel(&rgba, size, 6.0, 58.0 - 6.0), [r, g, b, 255]);
            // The corner is outside the rounded window.
            assert_eq!(pixel(&rgba, size, 0.5, 0.5)[3], 0);
        }
    }

    #[test]
    fn an_icon_file_has_a_bitmap_of_every_size() {
        let t = table();
        let file = ico(t, &t.nodes(&["tasks", "rules"]));
        assert_eq!(&file[0..6], &[0, 0, 1, 0, 9, 0]);
        for (i, &size) in ICO_SIZES.iter().enumerate() {
            let e = 6 + 16 * i;
            let side = if size == 256 { 0 } else { size };
            assert_eq!(u32::from(file[e]), side);
            assert_eq!(u32::from(file[e + 1]), side);
            assert_eq!(u16::from_le_bytes([file[e + 6], file[e + 7]]), 32);
            let len = u32::from_le_bytes(file[e + 8..e + 12].try_into().unwrap()) as usize;
            let at = u32::from_le_bytes(file[e + 12..e + 16].try_into().unwrap()) as usize;
            assert_eq!(
                len,
                40 + (size * size * 4 + size.div_ceil(32) * 4 * size) as usize
            );
            let header = &file[at..at + 40];
            assert_eq!(u32::from_le_bytes(header[0..4].try_into().unwrap()), 40);
            assert_eq!(
                i32::from_le_bytes(header[4..8].try_into().unwrap()),
                size as i32
            );
            assert_eq!(
                i32::from_le_bytes(header[8..12].try_into().unwrap()),
                2 * size as i32
            );
            assert!(at + len <= file.len());
        }
        let last = 6 + 16 * (ICO_SIZES.len() - 1);
        let end = u32::from_le_bytes(file[last + 8..last + 12].try_into().unwrap())
            + u32::from_le_bytes(file[last + 12..last + 16].try_into().unwrap());
        assert_eq!(end as usize, file.len());
    }

    #[test]
    fn the_bitmap_is_bgra_from_the_bottom_row() {
        // Two by two: red, green on top; blue, clear below.
        let rgba = [255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 0, 0, 0, 0];
        let b = bitmap(2, &rgba);
        assert_eq!(
            &b[40..56],
            &[255, 0, 0, 255, 0, 0, 0, 0, 0, 0, 255, 255, 0, 255, 0, 255]
        );
        assert_eq!(b.len(), 40 + 16 + 8);
    }
}
