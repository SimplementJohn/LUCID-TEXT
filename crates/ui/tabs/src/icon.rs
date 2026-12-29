//! Drawn rather than taken from a font: Linux has none with these.

use std::f32::consts::PI;

use gpui_kit::*;

#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    Left,
    Right,
    Down,
    Plus,
    Cross,
    Dot,
    /// What leaves no trace.
    Ghost,
    /// Saving.
    Disk,
    /// Something that comes from elsewhere.
    Download,
    /// Something to know: a round with an i.
    Info,
}

/// In the middle of its parent, which has a position.
pub fn draw(icon: Icon, color: impl Into<Hsla>) -> impl IntoElement {
    let color = color.into();
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let center = bounds.center();
            let at = |x: f32, y: f32| center + point(px(x), px(y));
            let path = match icon {
                Icon::Left => lines(&[&[at(2., -4.), at(-2., 0.), at(2., 4.)]]),
                Icon::Right => lines(&[&[at(-2., -4.), at(2., 0.), at(-2., 4.)]]),
                Icon::Down => lines(&[&[at(-4., -2.), at(0., 2.), at(4., -2.)]]),
                Icon::Plus => lines(&[&[at(-5., 0.), at(5., 0.)], &[at(0., -5.), at(0., 5.)]]),
                Icon::Cross => lines(&[&[at(-3.5, -3.5), at(3.5, 3.5)], &[at(-3.5, 3.5), at(3.5, -3.5)]]),
                Icon::Dot => {
                    let dot = Bounds::centered_at(center, size(px(8.), px(8.)));
                    return window.paint_quad(fill(dot, color).corner_radii(px(4.)));
                }
                Icon::Download => lines(&[
                    &[at(0., -5.5), at(0., 1.5)],
                    &[at(-3., -1.5), at(0., 1.5), at(3., -1.5)],
                    &[at(-5., 2.), at(-5., 5.), at(5., 5.), at(5., 2.)],
                ]),
                Icon::Disk => lines(&[
                    &[
                        at(3., -5.5),
                        at(-5.5, -5.5),
                        at(-5.5, 5.5),
                        at(5.5, 5.5),
                        at(5.5, -3.),
                        at(3., -5.5),
                    ],
                    &[at(-2.5, -5.5), at(-2.5, -2.), at(2., -2.), at(2., -5.5)],
                    &[at(-3., 5.5), at(-3., 1.), at(3., 1.), at(3., 5.5)],
                ]),
                Icon::Info => {
                    let dot = Bounds::centered_at(at(0., -3.), size(px(2.), px(2.)));
                    window.paint_quad(fill(dot, color).corner_radii(px(1.)));
                    let round: Vec<_> = (0..=32)
                        .map(|step| (step as f32 * PI / 16.).sin_cos())
                        .map(|(sin, cos)| at(7. * cos, 7. * sin))
                        .collect();
                    lines(&[&round, &[at(0., -0.5), at(0., 3.8)]])
                }
                Icon::Ghost => {
                    for x in [-2.2, 2.2] {
                        let eye = Bounds::centered_at(at(x, -1.), size(px(2.), px(2.6)));
                        window.paint_quad(fill(eye, color).corner_radii(px(1.)));
                    }
                    lines(&[&ghost(at)])
                }
            };
            if let Ok(path) = path {
                window.paint_path(path, color);
            }
        },
    )
    .absolute()
    .inset_0()
}

fn lines(lines: &[&[Point<Pixels>]]) -> Result<Path> {
    let mut path = PathBuilder::stroke(px(1.3));
    for line in lines {
        path.move_to(line[0]);
        for point in &line[1..] {
            path.line_to(*point);
        }
    }
    path.build()
}

/// A round head, straight sides, three waves below.
fn ghost(at: impl Fn(f32, f32) -> Point<Pixels>) -> Vec<Point<Pixels>> {
    const STEPS: usize = 16;
    let head = (0..=STEPS).map(|step| {
        let angle = PI + PI * step as f32 / STEPS as f32;
        at(5.5 * angle.cos(), -1. + 5.5 * angle.sin())
    });
    let waves = (0..=3 * STEPS).map(|step| {
        let along = step as f32 / (3 * STEPS) as f32;
        at(5.5 - 11. * along, 5.8 - 1.4 * (3. * PI * along).sin().abs())
    });
    head.chain(waves).chain([at(-5.5, -1.)]).collect()
}
