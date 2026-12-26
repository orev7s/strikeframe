//! Public render + interchange regressions using actual local files.
use glam::Vec3;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};
use strike_stage::Camera;
use strikeframe::{
    render::{Engine, View, asset_info},
    scene::{Backdrop, Document, Scene},
};

struct Sandbox(PathBuf);
impl Sandbox {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "strikeframe-mesh-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn obj(&self, src: &str) -> PathBuf {
        let p = self.0.join("tile.obj");
        fs::write(&p, src).unwrap();
        p
    }
    fn scene(&self, body: &str) -> Scene {
        let doc =
            Document::parse(&format!("scene Lens size=192x128 bg=clear bloom=0\n{body}")).unwrap();
        Scene::compile(&doc, &self.0).unwrap()
    }
}
impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
const SQUARE: &str =
    "o Tile\nv -1 -1 0\nv 1 -1 0\nv 1 1 0\nv -1 1 0\nvn 0 0 1\nf -4//1 -3//1 -2//1 -1//1\n";
fn pixel_at(rgba: &[u8], v: View, p: [f32; 3]) -> [u8; 4] {
    let (w, h) = v.size;
    let [x, y, _] = Camera::new(w, h, v.reverse).project(p);
    rgba.as_chunks::<4>().0[y as usize * w as usize + x as usize]
}

#[test]
fn obj_validation_and_cache_invalidation() {
    let d = Sandbox::new();
    let p = d.obj(SQUARE);
    let report = asset_info(&p).unwrap();
    assert_eq!(report["triangles"], 2);
    assert_eq!(report["parts"][0]["name"], "Tile");
    let mut e = Engine::new();
    let s = d.scene("mesh panel path=tile.obj");
    let v = View::new(&s);
    let baseline = e.frame(&s, 0.5, v).unwrap();
    for bad in [
        "v NaN 0 0",
        "v 0 0 0\nf 1 1 2",
        "v 0 0 0\nf 1 1 1",
        "mtllib external.mtl",
        "usemtl Opal",
        "v 1 0 0\nf 0 1 1",
        "f 1 2 3",
        "vn 0 0 0",
    ] {
        d.obj(bad);
        let err = e.frame(&s, 0.5, v).unwrap_err();
        assert!(err.contains("panel") && err.contains("tile.obj"), "{err}");
    }
    d.obj(&SQUARE.replace("-1 -1 0", "-1 -2 0"));
    assert_ne!(baseline, e.frame(&s, 0.5, v).unwrap());
    d.obj(SQUARE);
    assert_eq!(baseline, e.frame(&s, 0.5, v).unwrap());
    fs::remove_file(p).unwrap();
    assert!(e.frame(&s, 0.5, v).is_err());
}

#[test]
fn intersecting_faces_have_order_independent_visibility() {
    let d = Sandbox::new();
    let scene = d.scene("mesh crossing path=tile.obj");
    let mut e = Engine::new();
    let v = View::new(&scene);
    let vertices = "v -1 -1 -0.5 1 0 0\nv 1 -1 0.5 1 0 0\nv 0 1 0 1 0 0\nv -1 -1 0.5 0 1 0\nv 1 -1 -0.5 0 1 0\nv 0 1 0 0 1 0\n";
    for reverse in [false, true] {
        let v = View { reverse, ..v };
        d.obj(&format!("{vertices}f 1 2 3\nf 4 5 6"));
        let baseline = e.frame(&scene, 0.5, v).unwrap();
        let colors = baseline.as_chunks::<4>().0;
        assert!(colors.iter().filter(|p| p[0] > p[1]).count() > 5);
        assert!(colors.iter().filter(|p| p[1] > p[0]).count() > 5);
        d.obj(&format!("{vertices}f 4 5 6\nf 1 2 3\n"));
        assert_eq!(e.frame(&scene, 0.5, v).unwrap(), baseline);
    }
}

#[test]
fn depth_stage_masks_fades_and_lights() {
    let d = Sandbox::new();
    d.obj(SQUARE);
    let mut e = Engine::new();
    let mut frame = |text: &str, bg: Backdrop| {
        let s = d.scene(text);
        let v = View {
            bg,
            ..View::new(&s)
        };
        let pixels = e.frame(&s, 0.3, v).unwrap();
        pixel_at(&pixels, v, [-1.7, 1., 0.])
    };
    let panel = "mesh panel path=tile.obj pos=target radius=.7";
    let clear = Backdrop::Clear;
    let hidden = frame(panel, Backdrop::Stage);
    assert_eq!(hidden, frame("", Backdrop::Stage));
    let base = frame(panel, clear);
    assert_eq!(base[3], 255);
    assert_eq!(frame(&format!("{panel} opacity=.5"), clear)[3], 128);
    assert_eq!(frame(&format!("{panel} mask=floor"), clear), [0; 4]);
    assert_eq!(frame(&format!("{panel} mask=target"), clear), base);
    let far = "field paint expr=1 pos=target radius=3 blend=over bias=-1 color=ff1200";
    let near = far.replace("bias=-1", "bias=1");
    for behind in [format!("{panel}\n{far}"), format!("{far}\n{panel}")] {
        assert_eq!(frame(&behind, clear), base);
    }
    assert_eq!(frame(&format!("{near}\n{panel}"), clear), [255, 18, 0, 255]);
    assert_eq!(
        frame(&format!("{panel}\n{near} mask=panel"), clear),
        [255, 18, 0, 255]
    );
    let closer = "mesh front path=tile.obj pos=-2.24,1.54,.64 radius=1 color=00ff00";
    let front = frame(closer, clear);
    assert_ne!(front, base);
    for pair in [format!("{panel}\n{closer}"), format!("{closer}\n{panel}")] {
        assert_eq!(
            frame(
                &format!("{pair}\n{near} mask=panel").replace("bias=1", "bias=12"),
                clear
            ),
            front
        );
    }
    let lit = frame(
        &format!("light red pos=-2,1.2,.6 color=f00 radius=2 power=3\n{panel}"),
        clear,
    );
    assert!(lit[0] > base[0]);
    assert_eq!(
        frame(&format!("{panel}\nlight red pos=10,1,0 radius=2"), clear),
        base
    );
    assert_eq!(
        frame(&format!("{panel} opacity=.5"), Backdrop::Solid(Vec3::ZERO))[3],
        255
    );
}

#[test]
fn public_glb_demo_and_shutter_samples_are_seekable() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/mesh");
    let report = asset_info(&dir.join("jewel.glb")).unwrap();
    assert_eq!(report["part_count"], 4);
    assert_eq!(report["materials"], 7);
    let doc = Document::parse(&fs::read_to_string(dir.join("ascension.fx")).unwrap()).unwrap();
    let s = Scene::compile(&doc, &dir).unwrap();
    let mut e = Engine::new();
    let v = View {
        size: (114, 76),
        ..View::new(&s)
    };
    let blank = e.neutral(v).unwrap().to_vec();
    assert_eq!(e.frame(&s, 0., v).unwrap(), blank);
    assert_eq!(e.frame(&s, s.duration, v).unwrap(), blank);
    let hit = s.marks["hit"];
    let peak = e.frame(&s, hit, v).unwrap();
    assert_ne!(blank, peak);
    assert_ne!(peak, e.frame(&s, hit + 0.29, v).unwrap());
    assert_ne!(peak, e.frame(&s, hit, View { reverse: true, ..v }).unwrap());
    assert_eq!(peak, e.frame(&s, hit, v).unwrap());
    let d = Sandbox::new();
    d.obj(SQUARE);
    let moving =
        d.scene("mesh tile path=tile.obj pitch=12,64 roll=90,30 angle=0,180 count=44 seed=2 x=0,1");
    let at = 0.43;
    for samples in 1..=16 {
        let v = View {
            samples,
            bg: Backdrop::Clear,
            ..v
        };
        let a = e.frame(&moving, at, v).unwrap();
        e.frame(&moving, 0.93, v).unwrap();
        assert_eq!(a, e.frame(&moving, at, v).unwrap());
        assert!(a.as_chunks::<4>().0.iter().any(|p| p[3] > 0));
    }
}

#[test]
fn painted_fan_keeps_both_sides_and_stage_at_rest() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/mesh");
    let report = asset_info(&dir.join("tidefan.glb")).unwrap();
    assert_eq!(report["textures"]["images"], 1);
    assert_eq!(report["textures"]["triangles"], 80);
    let doc = Document::parse(&fs::read_to_string(dir.join("tidefan.fx")).unwrap()).unwrap();
    let scene = Scene::compile(&doc, &dir).unwrap();
    let mut engine = Engine::new();
    for reverse in [false, true] {
        let v = View {
            reverse,
            size: (240, 160),
            samples: 3,
            ..View::new(&scene)
        };
        let blank = engine.neutral(v).unwrap().to_vec();
        let peak = engine.frame(&scene, scene.marks["hit"], v).unwrap();
        assert_eq!(engine.frame(&scene, 0., v).unwrap(), blank);
        assert_eq!(engine.frame(&scene, scene.duration, v).unwrap(), blank);
        assert_eq!(engine.frame(&scene, scene.marks["hit"], v).unwrap(), peak);
        assert_ne!(blank, peak);
    }
}
