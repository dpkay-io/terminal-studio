//! The pieces a mesh of triangles is made of, and how one that is neither a
//! letter nor a box is put into words.

use std::ops::Range;

use egui::epaint::{Mesh, Vertex};
use egui::{Pos2, Rect};

use super::drawing::{at, hex};
use super::terminal_drawing::Tint;

/// Triangles that hang together: their run of vertices, and of indices.
pub(super) struct Piece {
    pub(super) vertices: Range<usize>,
    pub(super) indices: Range<usize>,
}

/// Every piece of `mesh`. They are added one after another, so each has a
/// run of vertices to itself.
pub(super) fn pieces(mesh: &Mesh) -> Vec<Piece> {
    const CORNERS: usize = 3;
    let mut pieces: Vec<Piece> = Vec::new();
    for (at, triangle) in mesh.indices.as_chunks::<CORNERS>().0.iter().enumerate() {
        let corners = triangle.iter().map(|&i| i as usize);
        let first = corners.clone().min().unwrap_or_default();
        let end = corners.max().unwrap_or_default() + 1;
        let indices = at * CORNERS..(at + 1) * CORNERS;
        match pieces.last_mut() {
            Some(Piece {
                vertices,
                indices: i,
            }) if first < vertices.end && end > vertices.start => {
                vertices.start = vertices.start.min(first);
                vertices.end = vertices.end.max(end);
                i.end = indices.end;
            }
            _ => pieces.push(Piece {
                vertices: first..end,
                indices,
            }),
        }
    }
    pieces
}

/// Whether `points` are the corners of `rect`, all of them, and nothing else.
pub(super) fn is_box(points: &[Pos2], rect: Rect) -> bool {
    let corners = [
        rect.left_top(),
        rect.right_top(),
        rect.left_bottom(),
        rect.right_bottom(),
    ];
    points.iter().all(|point| corners.contains(point))
        && corners.iter().all(|corner| points.contains(corner))
}

/// Every point with its colour, then the points of each triangle. For more
/// than a person would read, their number and a checksum of the same text.
pub(super) fn points(vertices: &[Vertex], triangles: &[u32], tint: &Tint) -> String {
    const READABLE: usize = 16;
    let points: Vec<String> = vertices
        .iter()
        .map(|v| format!("{} {}", at(v.pos + tint.moved), hex(tint.apply(v.color))))
        .collect();
    let all = format!("{}; {triangles:?}", points.join(", "));
    if vertices.len() <= READABLE {
        all
    } else {
        format!(
            "of {} points, checksum {:016x}",
            vertices.len(),
            checksum(&all)
        )
    }
}

/// FNV-1a: the same on every system and in every version of Rust.
fn checksum(text: &str) -> u64 {
    const START: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    text.bytes().fold(START, |sum, byte| {
        (sum ^ u64::from(byte)).wrapping_mul(PRIME)
    })
}
