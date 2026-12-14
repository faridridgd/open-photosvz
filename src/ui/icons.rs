//! SVG icons without an SVG rasteriser dependency.
//!
//! The icons in `assets/icons/*.svg` are original, MIT-licensed artwork drawn on a
//! 24x24 grid with 2 px round strokes. They only use `path` (M L H V C Z, absolute and
//! relative), `circle`, `rect` (with `rx`), `line` and `polyline` elements. This tiny
//! parser flattens them into polylines which egui strokes at any scale/DPI, so icons are
//! always crisp and follow the theme colours (`currentColor`).

use super::icon_list::{ALL_ICONS, Icon};
use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, vec2};
use std::collections::HashMap;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Polyline {
    pub points: Vec<(f32, f32)>,
    pub closed: bool,
    pub filled: bool,
}

#[derive(Clone, Debug, Default)]
pub struct ParsedIcon {
    pub polylines: Vec<Polyline>,
}

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let needle = format!(" {name}=\"");
    let start = tag.find(&needle)? + needle.len();
    let end = tag[start..].find('"')? + start;
    Some(&tag[start..end])
}

fn num(tag: &str, name: &str, default: f32) -> f32 {
    attr(tag, name)
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(default)
}

fn circle_points(cx: f32, cy: f32, r: f32) -> Vec<(f32, f32)> {
    let n = 28;
    (0..n)
        .map(|i| {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            (cx + r * a.cos(), cy + r * a.sin())
        })
        .collect()
}

fn rect_points(x: f32, y: f32, w: f32, h: f32, rx: f32) -> Vec<(f32, f32)> {
    let r = rx.min(w / 2.0).min(h / 2.0).max(0.0);
    if r <= 0.0 {
        return vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)];
    }
    let mut pts = Vec::new();
    let corners = [
        (x + w - r, y + r, -90.0f32),
        (x + w - r, y + h - r, 0.0),
        (x + r, y + h - r, 90.0),
        (x + r, y + r, 180.0),
    ];
    for (cx, cy, start) in corners {
        for i in 0..=5 {
            let a = (start + i as f32 * 18.0).to_radians();
            pts.push((cx + r * a.cos(), cy + r * a.sin()));
        }
    }
    pts
}

fn parse_path(d: &str) -> Vec<Polyline> {
    // Tokenise into command letters and numbers.
    let mut tokens: Vec<String> = Vec::new();
    let mut cur = String::new();
    let flush = |cur: &mut String, tokens: &mut Vec<String>| {
        if !cur.is_empty() {
            tokens.push(std::mem::take(cur));
        }
    };
    for ch in d.chars() {
        if ch.is_ascii_alphabetic() {
            flush(&mut cur, &mut tokens);
            tokens.push(ch.to_string());
        } else if ch == ',' || ch.is_whitespace() {
            flush(&mut cur, &mut tokens);
        } else if ch == '-' && !cur.is_empty() && !cur.ends_with('e') {
            flush(&mut cur, &mut tokens);
            cur.push(ch);
        } else {
            cur.push(ch);
        }
    }
    flush(&mut cur, &mut tokens);

    let mut out: Vec<Polyline> = Vec::new();
    let mut pts: Vec<(f32, f32)> = Vec::new();
    let (mut x, mut y) = (0.0f32, 0.0f32);
    let (mut sx, mut sy) = (0.0f32, 0.0f32);
    let mut i = 0usize;
    let mut cmd = ' ';
    let take = |i: &mut usize, tokens: &Vec<String>| -> Option<f32> {
        let v = tokens.get(*i)?.parse::<f32>().ok()?;
        *i += 1;
        Some(v)
    };
    let finish = |pts: &mut Vec<(f32, f32)>, out: &mut Vec<Polyline>, closed: bool| {
        if pts.len() >= 2 {
            out.push(Polyline {
                points: std::mem::take(pts),
                closed,
                filled: false,
            });
        } else {
            pts.clear();
        }
    };
    while i < tokens.len() {
        if tokens[i].len() == 1
            && tokens[i]
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic())
        {
            cmd = tokens[i].chars().next().unwrap_or(' ');
            i += 1;
            if cmd == 'Z' || cmd == 'z' {
                finish(&mut pts, &mut out, true);
                x = sx;
                y = sy;
                continue;
            }
        }
        let rel = cmd.is_ascii_lowercase();
        match cmd.to_ascii_uppercase() {
            'M' => {
                let (Some(a), Some(b)) = (take(&mut i, &tokens), take(&mut i, &tokens)) else {
                    break;
                };
                finish(&mut pts, &mut out, false);
                x = if rel { x + a } else { a };
                y = if rel { y + b } else { b };
                sx = x;
                sy = y;
                pts.push((x, y));
                cmd = if rel { 'l' } else { 'L' };
            }
            'L' => {
                let (Some(a), Some(b)) = (take(&mut i, &tokens), take(&mut i, &tokens)) else {
                    break;
                };
                x = if rel { x + a } else { a };
                y = if rel { y + b } else { b };
                pts.push((x, y));
            }
            'H' => {
                let Some(a) = take(&mut i, &tokens) else {
                    break;
                };
                x = if rel { x + a } else { a };
                pts.push((x, y));
            }
            'V' => {
                let Some(b) = take(&mut i, &tokens) else {
                    break;
                };
                y = if rel { y + b } else { b };
                pts.push((x, y));
            }
            'C' => {
                let mut v = [0.0f32; 6];
                let mut ok = true;
                for slot in &mut v {
                    match take(&mut i, &tokens) {
                        Some(n) => *slot = n,
                        None => {
                            ok = false;
                            break;
                        }
                    }
                }
                if !ok {
                    break;
                }
                let (ox, oy) = if rel { (x, y) } else { (0.0, 0.0) };
                let p0 = (x, y);
                let p1 = (v[0] + ox, v[1] + oy);
                let p2 = (v[2] + ox, v[3] + oy);
                let p3 = (v[4] + ox, v[5] + oy);
                for s in 1..=12 {
                    let t = s as f32 / 12.0;
                    let u = 1.0 - t;
                    let px = u * u * u * p0.0
                        + 3.0 * u * u * t * p1.0
                        + 3.0 * u * t * t * p2.0
                        + t * t * t * p3.0;
                    let py = u * u * u * p0.1
                        + 3.0 * u * u * t * p1.1
                        + 3.0 * u * t * t * p2.1
                        + t * t * t * p3.1;
                    pts.push((px, py));
                }
                x = p3.0;
                y = p3.1;
            }
            _ => break, // unsupported command: stop parsing this path (never panic)
        }
    }
    finish(&mut pts, &mut out, false);
    out
}

/// Parses the supported subset of SVG.
pub fn parse_svg(svg: &str) -> ParsedIcon {
    let mut icon = ParsedIcon::default();
    let mut rest = svg;
    while let Some(start) = rest.find('<') {
        let Some(end) = rest[start..].find('>') else {
            break;
        };
        let tag = &rest[start + 1..start + end];
        rest = &rest[start + end + 1..];
        let name = tag.split_whitespace().next().unwrap_or("");
        let tag_sp = format!(" {}", tag.trim_start_matches(name));
        let filled = attr(&tag_sp, "fill") == Some("currentColor");
        match name {
            "path" => {
                if let Some(d) = attr(&tag_sp, "d") {
                    icon.polylines.extend(parse_path(d));
                }
            }
            "circle" => icon.polylines.push(Polyline {
                points: circle_points(
                    num(&tag_sp, "cx", 0.0),
                    num(&tag_sp, "cy", 0.0),
                    num(&tag_sp, "r", 0.0),
                ),
                closed: true,
                filled,
            }),
            "rect" => icon.polylines.push(Polyline {
                points: rect_points(
                    num(&tag_sp, "x", 0.0),
                    num(&tag_sp, "y", 0.0),
                    num(&tag_sp, "width", 0.0),
                    num(&tag_sp, "height", 0.0),
                    num(&tag_sp, "rx", 0.0),
                ),
                closed: true,
                filled,
            }),
            "line" => icon.polylines.push(Polyline {
                points: vec![
                    (num(&tag_sp, "x1", 0.0), num(&tag_sp, "y1", 0.0)),
                    (num(&tag_sp, "x2", 0.0), num(&tag_sp, "y2", 0.0)),
                ],
                closed: false,
                filled: false,
            }),
            "polyline" => {
                if let Some(p) = attr(&tag_sp, "points") {
                    let nums: Vec<f32> = p
                        .split(|c: char| c == ',' || c.is_whitespace())
                        .filter(|s| !s.is_empty())
                        .filter_map(|s| s.parse().ok())
                        .collect();
                    icon.polylines.push(Polyline {
                        points: nums.chunks_exact(2).map(|c| (c[0], c[1])).collect(),
                        closed: false,
                        filled: false,
                    });
                }
            }
            _ => {}
        }
    }
    icon
}

/// All icons, parsed once at start-up.
pub struct IconSet {
    icons: HashMap<Icon, ParsedIcon>,
}

impl Default for IconSet {
    fn default() -> Self {
        Self::new()
    }
}

impl IconSet {
    pub fn new() -> Self {
        Self {
            icons: ALL_ICONS
                .iter()
                .map(|(i, svg)| (*i, parse_svg(svg)))
                .collect(),
        }
    }

    /// Paints `icon` centred in `rect` (the 24x24 grid is scaled to `rect`'s smaller side).
    pub fn paint(&self, painter: &Painter, icon: Icon, rect: Rect, color: Color32) {
        let Some(parsed) = self.icons.get(&icon) else {
            return;
        };
        let side = rect.width().min(rect.height());
        let k = side / 24.0;
        let origin = rect.center() - vec2(12.0 * k, 12.0 * k);
        let stroke = Stroke::new((2.0 * k).max(1.0), color);
        for pl in &parsed.polylines {
            let pts: Vec<Pos2> = pl
                .points
                .iter()
                .map(|(x, y)| origin + vec2(x * k, y * k))
                .collect();
            if pl.filled {
                painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
            } else if pl.closed {
                painter.add(Shape::closed_line(pts, stroke));
            } else {
                painter.add(Shape::line(pts, stroke));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_parses_to_geometry_inside_the_grid() {
        let set = IconSet::new();
        assert!(ALL_ICONS.len() >= 30);
        for (icon, svg) in ALL_ICONS {
            let p = set.icons.get(icon).unwrap();
            assert!(!p.polylines.is_empty(), "{icon:?} has no drawable geometry");
            for pl in &p.polylines {
                assert!(pl.points.len() >= 2, "{icon:?}");
                for (x, y) in &pl.points {
                    assert!(
                        (-0.5..=24.5).contains(x) && (-0.5..=24.5).contains(y),
                        "{icon:?} point {x},{y} outside the 24x24 grid"
                    );
                }
            }
            assert!(svg.contains("viewBox=\"0 0 24 24\""));
        }
    }

    #[test]
    fn path_commands() {
        let p = parse_path("M1 1 H5 V4 L1 4 Z");
        assert_eq!(p.len(), 1);
        assert!(p[0].closed);
        assert_eq!(
            p[0].points,
            vec![(1.0, 1.0), (5.0, 1.0), (5.0, 4.0), (1.0, 4.0)]
        );
        let rel = parse_path("m2 2 l3 0 v3");
        assert_eq!(rel[0].points, vec![(2.0, 2.0), (5.0, 2.0), (5.0, 5.0)]);
        let multi = parse_path("M0 0 L1 1 M5 5 L6 6");
        assert_eq!(multi.len(), 2);
        let neg = parse_path("M10-2L4-6");
        assert_eq!(neg[0].points, vec![(10.0, -2.0), (4.0, -6.0)]);
    }

    #[test]
    fn bezier_is_flattened_and_ends_at_target() {
        let p = parse_path("M0 0 C0 10 10 10 10 0");
        assert!(p[0].points.len() > 5);
        assert_eq!(*p[0].points.last().unwrap(), (10.0, 0.0));
    }

    #[test]
    fn malformed_input_never_panics() {
        for s in [
            "",
            "M",
            "M1",
            "C1 2 3",
            "Q1 2 3 4",
            "<path d=\"M\"/>",
            "<circle/>",
            "<rect width=\"x\"/>",
            "<<<>>>",
            "M1 1 L",
        ] {
            let _ = parse_path(s);
            let _ = parse_svg(s);
        }
    }

    #[test]
    fn shapes() {
        let svg = r#"<svg><circle cx="12" cy="12" r="3" fill="currentColor"/><rect x="2" y="2" width="10" height="8" rx="2"/></svg>"#;
        let p = parse_svg(svg);
        assert_eq!(p.polylines.len(), 2);
        assert!(p.polylines[0].filled);
        assert!(!p.polylines[1].filled && p.polylines[1].closed);
    }
}
