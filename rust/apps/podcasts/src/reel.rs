//! The tape recorder: tape goes from the left reel to the right one as the episode plays.
use kit::*;
use tune::Case;

struct Look {
    plate: [u32; 2],
    rim: u32,
    tape: u32,
    line: u32,
}
const L: Look = Look { plate: [0xFDFCF9, 0xD3D0C5], rim: 0xA9A69B, tape: 0x3B2A22, line: 0x5A4336 };
const D: Look = Look { plate: [0xD9DADC, 0x8E9196], rim: 0x63666A, tape: 0x2A1C16, line: 0x8A6853 };
const Y: f32 = 210.;
const X: [f32; 2] = [166., 418.];

fn arc(cx: f32, cy: f32, r: f32, a0: f32, a1: f32, v: &mut Vec<(f32, f32)>) {
    let n = 10;
    for i in 0..=n {
        let a = a0 + (a1 - a0) * i as f32 / n as f32;
        v.push((cx + r * a.sin(), cy - r * a.cos()));
    }
}
fn plate(g: &mut G, c: &Case, l: &Look, cx: f32) {
    g.shadow(cx - 118., Y - 110., 236., 236., 118., 16., c.shadow);
    let p = PathBuilder::from_circle(cx, Y, 118.).unwrap();
    g.fill(&p, G::linear((cx - 84., Y - 84.), (cx + 84., Y + 84.), &[(0., rgb(l.plate[0])), (1., rgb(l.plate[1]))]));
    g.stroke(&p, 2., rgb(l.rim));
}
fn reel(g: &mut G, c: &Case, l: &Look, cx: f32, tape: f32, turn: f32) {
    // three windows: a ring's part, a bit narrower outside
    let win = |r0: f32, r1: f32, m: f32| {
        let mut v = Vec::new();
        let h = |r: f32| 0.54 - (r - 58.) * 0.0009;
        arc(cx, Y, r1, m - h(r1), m + h(r1), &mut v);
        arc(cx, Y, r0, m + h(r0), m - h(r0), &mut v);
        poly(&v)
    };
    for i in 0..3 {
        let m = turn + i as f32 * std::f32::consts::TAU / 3.;
        g.path(&win(58., 95., m), rgb(l.plate[1]));
        if tape > 59. {
            g.path(&win(58., tape.min(95.), m), rgb(l.tape));
            for k in [0.72, 0.82, 0.92] {
                let r = tape * k;
                if r > 60. && r < 94. {
                    let mut v = Vec::new();
                    arc(cx, Y, r, m - 0.52, m + 0.52, &mut v);
                    let mut p = PathBuilder::new();
                    p.move_to(v[0].0, v[0].1);
                    v[1..].iter().for_each(|q| p.line_to(q.0, q.1));
                    g.stroke(&p.finish().unwrap(), 1.2, rgb(l.line).a(0.7));
                }
            }
        }
    }
    let p = PathBuilder::from_circle(cx, Y, 36.).unwrap();
    g.fill(&p, G::linear((cx, Y - 36.), (cx, Y + 36.), &[(0., rgb(c.knob[0])), (1., rgb(c.knob[1]))]));
    g.stroke(&p, 1.5, rgb(l.rim));
    for i in 0..3 {
        let a = turn + i as f32 * std::f32::consts::TAU / 3.;
        let (s, k) = a.sin_cos();
        let at = |u: f32, r: f32| (cx + u * k + r * s, Y + u * s - r * k);
        g.path(&poly(&[at(-3., 13.), at(3., 13.), at(3., 27.), at(-3., 27.)]), c.tx);
    }
    g.circle(cx, Y, 7., c.or);
}
fn size(done: f32) -> (f32, f32) {
    let r = |f: f32| (1600. + f.clamp(0., 1.) * 8400.).sqrt();
    (r(1. - done), r(done))
}
/// All that does not turn: for the ground. `done` 0..=1 of the tape is on the right.
pub fn still(g: &mut G, c: &Case, done: f32) {
    let l = if g.light { &L } else { &D };
    let (a, b) = size(done);
    let mut p = PathBuilder::new();
    p.move_to(166. - a, Y);
    p.line_to(84., 406.);
    p.quad_to(88., 426., 108., 426.);
    p.line_to(476., 426.);
    p.quad_to(496., 426., 500., 406.);
    p.line_to(418. + b, Y);
    let p = p.finish().unwrap();
    g.stroke(&p, 5., rgb(l.tape));
    g.stroke(&p, 2.5, rgb(l.line));
    X.iter().for_each(|x| plate(g, c, l, *x));
    for x in [104., 480.] {
        let p = PathBuilder::from_circle(x, 406., 17.).unwrap();
        g.fill(&p, G::linear((x, 389.), (x, 423.), &[(0., rgb(c.knob[0])), (1., rgb(c.knob[1]))]));
        g.stroke(&p, 1.5, rgb(l.rim));
    }
    g.shadow(222., 382., 140., 62., 10., 16., c.shadow);
    let p = rr(222., 374., 140., 62., 10.).unwrap();
    g.fill(&p, G::linear((0., 374.), (0., 436.), &[(0., rgb(c.knob[0])), (1., rgb(c.knob[1]))]));
    g.stroke(&p, 1.5, rgb(l.rim));
    g.circle(292., 405., 6., c.or);
}
/// The windows and the hubs; `turn`, radians, is how far the reels went.
pub fn turning(g: &mut G, c: &Case, done: f32, turn: f32) {
    let l = if g.light { &L } else { &D };
    let (a, b) = size(done);
    // a full reel turns slower
    reel(g, c, l, X[0], a, 0.24 + turn * 70. / a);
    reel(g, c, l, X[1], b, 0.87 + turn * 70. / b);
}
