use std::f32::consts::{FRAC_PI_2, PI};
use strike_field::Program;

fn sample(source: &str) -> f32 {
    Program::parse(source).unwrap().eval(0.3, -0.4, 0.25, 17.0)
}

fn near(value: f32, expected: f32) {
    assert!((value - expected).abs() < 2e-6, "{value} != {expected}");
}

#[test]
fn inputs_constants_and_polar_coordinates() {
    fn check<T: Send + Sync + Clone + std::fmt::Debug>() {}
    check::<Program>();
    near(sample("x+y+t+seed"), 17.15);
    near(sample("r"), 0.5);
    near(sample("a"), (-0.4_f32).atan2(0.3));
    near(sample("tau-2*pi"), 0.0);
    let angle = Program::parse("a").unwrap();
    near(angle.eval(0., 1., 0., 0.), FRAC_PI_2);
    near(angle.eval(-1., 0., 0., 0.), PI);
    near(angle.eval(0., 0., 0., 0.), 0.);
}

#[test]
fn operator_precedence_and_associativity() {
    for (expr, expected) in [
        ("1 + 2 * 3 - 4 / 2", 5.0),
        ("8 / 2 / 2", 2.0),
        ("-2^2", -4.0),
        ("(-2)^2", 4.0),
        ("2^3^2", 512.0),
        ("2^-2", 0.25),
        ("2*3%4", 2.0),
        ("-7%3", -1.0),
        ("mod(-7,3)", 2.0),
        (" +.5e1\n - 3. + 1E-2 ", 2.01),
        ("--x - -y", -0.1),
        ("(x+y)*t", -0.025),
    ] {
        near(sample(expr), expected);
    }
}

#[test]
fn functions_use_shader_conventions() {
    for (expr, expected) in [
        ("sin(pi/2)+cos(tau)+tan(0)", 2.0),
        ("atan2(1,0)-asin(1)+acos(0)-atan(1)", PI / 4.0),
        ("min(abs(y), max(t,x))", 0.3),
        ("sign(y)+sign(x)+sign(0)", 0.0),
        ("floor(y)+ceil(x)+round(.6)", 1.0),
        ("fract(y)", 0.6),
        ("pow(2,3)-exp2(3)+log(exp(2))", 2.0),
        ("sqrt(16)+log2(8)", 7.0),
        ("mix(1, 5, t)", 2.0),
        ("mix(1, 5, 2)", 9.0),
        ("clamp(y,0,1)+clamp(5,2,1)", 2.0),
        ("saturate(seed)", 1.0),
        ("step(t,t)+step(.3,t)", 1.0),
        ("smoothstep(0,1,t)", 0.15625),
        ("smoothstep(1,0,t)", 0.84375),
        ("smoothstep(t,t,t)", 1.0),
        ("length(x,y)", 0.5),
        ("circle(x,y,.6)", -0.1),
        ("box(0,0,2,1)", -1.0),
        ("box(-4,6,1,2)", 5.0),
    ] {
        near(sample(expr), expected);
    }
}

#[test]
fn invalid_math_is_local_and_outputs_are_finite() {
    near(sample("1/0 + 0%0 + sqrt(-1) + log(0) + exp(1000) + 2"), 2.);
    near(sample("pow(y, .5) + x/(t-t) + t"), 0.25);
    for expr in [
        "clamp(x,y,t)",
        "1/(r-t)",
        "a^seed",
        "smoothstep(x,y,t)",
        "fbm(x,y)",
        "mod(x,t)",
        "x+y+t+seed",
    ] {
        let program = Program::parse(expr).unwrap();
        for x in [f32::NAN, f32::INFINITY, f32::MIN, f32::MAX, 0., -0.] {
            assert!(program.eval(x, -x, x, x).is_finite(), "{expr} at {x}");
        }
    }
}

#[test]
fn noise_is_coherent_seeded_and_repeatable() {
    for source in ["noise(x,y)", "fbm(x,y)"] {
        let p = Program::parse(source).unwrap();
        let clone = p.clone();
        for i in -20..=20 {
            let x = i as f32 * 0.125;
            let first = p.eval(x, 0.72, 0., 2.);
            assert!((0.0..=1.0).contains(&first));
            assert_eq!(first, clone.eval(x, 0.72, 1., 2.));
            assert!((first - p.eval(x + 1e-5, 0.72, 0., 2.)).abs() < 0.001);
        }
        assert_ne!(p.eval(1., 1., 0., 0.), p.eval(-1., -1., 0., 0.));
    }
    // Even calls with literal coordinates must observe the runtime seed.
    let p = Program::parse("noise(0,0)+fbm(2,3)").unwrap();
    assert_ne!(p.eval(0., 0., 0., 1.), p.eval(0., 0., 0., 2.));
}

#[test]
fn diagnostics_locate_malformed_input() {
    for (source, column, detail) in [
        ("", 1, "expected expression"),
        ("1e+", 4, "exponent"),
        (".", 1, "digits"),
        ("1e1000", 1, "range"),
        ("x x", 3, "unexpected"),
        ("x + )", 5, "expected expression"),
        ("(x", 3, "close group"),
        ("x;exit()", 2, "unexpected"),
        ("x + ☄", 5, "☄"),
        ("rain + 1", 1, "unknown variable"),
        ("rain(x)", 1, "unknown function"),
        ("sin x", 5, "expected '('"),
        ("sin()", 5, "1 argument"),
        ("cos(1,2)", 6, "1 argument"),
        ("mix(x,y)", 8, "3 arguments"),
        ("noise(x,)", 9, "2 arguments"),
        ("pow(x y)", 7, "expected ','"),
    ] {
        let error = Program::parse(source).unwrap_err();
        assert!(
            error.starts_with(&format!("line 1, column {column} ")),
            "{source}: {error}"
        );
        assert!(error.contains(detail), "{source}: {error}");
    }
    let error = Program::parse("x +\n\n  bad").unwrap_err();
    assert!(error.starts_with("line 3, column 3 (byte 7)"), "{error}");
}

#[test]
fn limits_cover_nested_flat_and_constant_expressions() {
    let chain = |term: &str, n: usize| std::iter::repeat_n(term, n).collect::<Vec<_>>().join("+");
    let largest = Program::parse(&chain("x", 253)).unwrap();
    assert_eq!(largest.eval(1., 0., 0., 0.), 253.);
    assert!(
        Program::parse(&chain("x", 254))
            .unwrap_err()
            .contains("instructions")
    );
    assert!(
        Program::parse(&chain("1", 513))
            .unwrap_err()
            .contains("terms")
    );
    assert!(
        Program::parse(&" ".repeat(4097))
            .unwrap_err()
            .contains("bytes")
    );
    for expr in [
        format!("{}x{}", "(".repeat(500), ")".repeat(500)),
        format!("{}x", "-".repeat(500)),
        format!("{}x", "x^".repeat(500)),
        format!("{}x{}", "sin(".repeat(500), ")".repeat(500)),
    ] {
        assert!(Program::parse(&expr).unwrap_err().contains("deeply"));
    }
}

#[test]
fn documented_fields_render_and_move() {
    let examples = include_str!("../README.md")
        .split("```text\n")
        .skip(1)
        .map(|block| Program::parse(block.lines().next().unwrap()).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(examples.len(), 4);
    for p in examples {
        let mut brightest = 0.0_f32;
        let mut motion = 0.0_f32;
        for i in 0..64 {
            for j in 0..64 {
                let x = (i as f32 + 0.5) / 32.0 - 1.0;
                let y = (j as f32 + 0.5) / 32.0 - 1.0;
                let first = p.eval(x, y, 0.25, 17.0);
                let second = p.eval(x, y, 0.5, 17.0);
                assert!(first.is_finite() && second.is_finite());
                brightest = brightest.max(second);
                motion = motion.max((second - first).abs());
            }
        }
        assert!(brightest > 0.8 && motion > 0.25);
    }
}

#[test]
fn eight_lanes_are_independent_and_match_scalar_evaluation() {
    let xs = [
        f32::NAN,
        f32::INFINITY,
        -3.1,
        -1.,
        -0.,
        0.25,
        1.25,
        f32::MAX,
    ];
    let ys = [0.6, -0., -1.4, 1., 0., f32::NEG_INFINITY, -0.25, 13.];
    for expr in [
        "x",
        "seed",
        "t",
        "x+y*(-x)/y",
        "x%y+mod(x,t)",
        "min(r,a)+pow(x,t)+y^2",
        "sin(x)+cos(y)-tan(x)",
        "asin(x)+acos(y)+atan(y)+atan2(x,y)",
        "abs(x)+sign(y)",
        "floor(x)+ceil(y)+round(x)+fract(y)",
        "exp(x)+exp2(y)-log(x)-log2(y)+sqrt(y)",
        "mix(clamp(x,y,t),saturate(y),step(t,x))",
        "smoothstep(x,t,y)+smoothstep(y,y,x)",
        "noise(x,y)+fbm(3*x+t,y)",
        "circle(x,y,t)+box(x,y,t,x)+length(x,y)",
    ] {
        let program = Program::parse(expr).unwrap();
        for (t, seed) in [(0.375, 92.), (1., -0.), (f32::NAN, f32::INFINITY)] {
            let batch = program.eval8(xs, ys, t, seed);
            for lane in 0..8 {
                let scalar = program.eval(xs[lane], ys[lane], t, seed);
                assert_eq!(
                    batch[lane].to_bits(),
                    scalar.to_bits(),
                    "{expr}, lane {lane}"
                );
            }
        }
    }
}
