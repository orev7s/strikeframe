use super::*;
use strikeframe::scene::Document;

fn scene(text: &str) -> Scene {
    Scene::compile(&Document::parse(text).unwrap(), Path::new(".")).unwrap()
}

#[test]
fn seeks_inside_short_events_and_recovers_without_scanning() {
    let s = scene("scene A dur=59s\nmark hit 40s\nflash pop at=hit dur=2ms");
    let times = sampling::select(&[&s], &[], &[]).unwrap();
    assert_eq!(times.len(), 6);
    assert!(times.windows(2).all(|w| w[0] < w[1]));
    assert!(times.iter().any(|&t| t < 40.));
    assert!(times.contains(&40.));
    assert!(times.iter().any(|&t| t > 40. && t < 40.002));
    assert!(times.iter().any(|&t| t > 40.002));
}

#[test]
fn union_clock_keeps_requested_order_and_rejects_bad_times() {
    let a = scene("scene A dur=1s\nring r dur=1.002");
    let b = scene("scene B dur=2s\nring r dur=1.002");
    let auto = sampling::select(&[&a, &b], &[], &[]).unwrap();
    assert!(auto.iter().any(|&t| 1. < t && t < 1.002));
    let times = [1.5, 0.2, 2., 1.5];
    assert_eq!(sampling::select(&[&a, &b], &times, &[]).unwrap(), times);
    for t in [-1., 2.01, f32::NAN, f32::INFINITY] {
        assert!(sampling::select(&[&a, &b], &[t], &[]).is_err());
    }
    assert!(sampling::select(&[&a], &[0.; 65], &[]).is_err());
}

#[test]
fn transparent_color_and_alpha_deltas_have_inclusive_bounds() {
    let a = [255, 0, 0, 0, 255, 0, 0, 128, 0, 0, 0, 0, 0, 0, 0, 255];
    let b = [0, 255, 0, 0, 0, 255, 0, 128, 0, 0, 0, 9, 255, 255, 255, 255];
    let delta = Delta::between(&a, &b, 2, None);
    assert_eq!(delta.nonzero_pixels, 3);
    assert_eq!(delta.changed_pixels, 3);
    assert_eq!(delta.changed_pct, 75.);
    assert_eq!(delta.white_pct, 25.);
    assert_eq!(delta.clipped_pixels, 1);
    assert_eq!(delta.edges, ["top", "right", "bottom"]);
    assert_eq!(delta.bounds, Some([0, 0, 1, 1]));
    assert_eq!(delta.mean_delta, (128. + 9. + 255.) / 4.);
    assert_eq!(Delta::between(&a, &a, 2, None).bounds, None);
}

#[test]
fn caption_stays_outside_the_pixels_even_on_small_frames() {
    let mut s = Sheet::new((16, 16), 1, false);
    let rgba = [2, 4, 6, 28].repeat(256);
    s.frame(0, &rgba);
    s.label(0, 50.123456, "", "HIT + SAMPLE MAX", GOLD);
    assert_eq!(
        s.image
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|&&p| p == [2, 4, 6, 28])
            .count(),
        256
    );
}

#[test]
fn reports_indirect_timing_curve_and_sound_edits() {
    let a = scene("scene A\nmark hit 1s\nflash pop at=hit\nsfx thud impact at=hit\nring old");
    let b = scene(
        "scene A\nmark hit 1.12s\nflash pop at=hit power=1,2,1\nsfx thud impact at=hit pitch=2\nring new",
    );
    let edits = edits::between(&a, &b);
    assert_eq!(edits.timing_ms["hit.at"], 120.);
    assert_eq!(edits.fields["pop"], ["at", "power"]);
    assert_eq!(edits.fields["thud"], ["at", "pitch"]);
    assert_eq!(edits.fields["new"], ["added"]);
    assert_eq!(edits.fields["old"], ["removed"]);
    assert!(edits::between(&a, &a).fields.is_empty());
}

#[test]
fn audio_only_change_and_silent_padding() {
    let a = scene("scene A dur=10ms");
    let b = scene("scene B dur=20ms");
    let c = scene("scene B dur=20ms\nsfx tap crack at=12ms dur=5ms");
    let x = sound::mix(&a).unwrap();
    assert_eq!(
        sound::compare(&x, &sound::mix(&b).unwrap())["changed"],
        false
    );
    let diff = sound::compare(&x, &sound::mix(&c).unwrap());
    assert_eq!(diff["changed"], true);
    assert!(diff["first_change_s"].as_f64().unwrap() >= 0.012);
}

#[test]
fn display_matte_keeps_alpha_correct_and_opaque_pixels_unchanged() {
    let mut s = Sheet::new((16, 16), 1, false);
    let mut pixels = [255, 0, 0, 0].repeat(256);
    pixels[0..4].copy_from_slice(&[23, 44, 66, 255]);
    s.frame(0, &pixels);
    s.matte();
    let rows = s.image.pixels.as_chunks::<4>().0;
    assert!(rows.iter().all(|p| p[3] == 255));
    assert_eq!(rows.iter().filter(|&&p| p != picture::INK).count(), 1);
    assert!(rows.contains(&[23, 44, 66, 255]));
}

#[test]
fn no_false_audio_delta_below_wav_resolution() {
    let s = scene("scene A dur=10ms");
    let a = sound::mix(&s).unwrap();
    let mut b = sound::mix(&s).unwrap();
    b.samples[0][0] = 1e-9;
    assert_eq!(sound::compare(&a, &b)["changed"], false);
    b.samples[4][0] = 1e-6;
    assert_eq!(sound::compare(&a, &b)["changed"], true);
}
