//! Reckons with several numbers at once, as what decodes sound or recognizes
//! speech does (SIMD).

use std::arch::wasm32::*;

/// What comes of a number, by the instructions of one of the two proposals.
pub fn reckon(which: &str, number: i32) -> String {
    match which {
        "plain" => plain(number),
        "relaxed" => relaxed(number),
        _ => format!("there are no {which} ones"),
    }
}

fn shown(lanes: v128) -> String {
    let lanes = [
        i32x4_extract_lane::<0>(lanes),
        i32x4_extract_lane::<1>(lanes),
        i32x4_extract_lane::<2>(lanes),
        i32x4_extract_lane::<3>(lanes),
    ];
    lanes.map(|lane| lane.to_string()).join(",")
}

#[target_feature(enable = "simd128")]
fn plain(number: i32) -> String {
    let row = i32x4(number, number + 1, number + 2, number + 3);
    let squares = i32x4_mul(row, row);
    let turned = i32x4_shuffle::<3, 2, 5, 4>(row, squares);
    let whole = i32x4_trunc_sat_f32x4(f32x4(1e20, -1.5, f32::NAN, number as f32 + 0.9));
    let set = i8x16_popcnt(row);
    let long = i64x2_splat(i64::from(number) << 40);
    let long = i64x2_extract_lane::<1>(i64x2_mul(long, i64x2_splat(3)));
    let rows = [squares, turned, whole, set].map(shown);
    format!("{} {long}", rows.join(" "))
}

/// Only with numbers for which every processor gives the same.
#[target_feature(enable = "simd128,relaxed-simd")]
fn relaxed(number: i32) -> String {
    let row = i32x4(number, number + 1, number + 2, number + 3);
    let parts = f32x4_convert_i32x4(row);
    let sums = f32x4_relaxed_madd(parts, f32x4_splat(2.0), f32x4_splat(1.5));
    let whole = i32x4_relaxed_trunc_f32x4(sums);
    let first = i8x16_relaxed_swizzle(row, i32x4_splat(0x0302_0100));
    let mask = i32x4(-1, 0, -1, 0);
    let either = i32x4_relaxed_laneselect(whole, first, mask);
    let least = i32x4_relaxed_trunc_f32x4(f32x4_relaxed_min(sums, f32x4_splat(18.0)));
    let dot = i32x4_relaxed_dot_i8x16_i7x16_add(row, i8x16_splat(2), row);
    let rows = [whole, first, either, least, dot].map(shown);
    rows.join(" ")
}
