//! Sample Rust gameplay plugin: spins its object and pulls a "Marker" object toward +X.

use fabr_math::Vec3;
use fabr_script::export_behaviour;
use fabr_script::plugin::{Behaviour, Context};

struct Spinner {
    degrees_per_second: f32,
}

impl Behaviour for Spinner {
    fn new(_ctx: &Context) -> Self {
        Self {
            degrees_per_second: 120.0,
        }
    }

    fn start(&mut self, ctx: &Context) {
        ctx.log(format!("rust spin start: {}", ctx.object_name()));
    }

    fn update(&mut self, ctx: &Context, dt: f32) {
        ctx.transform()
            .rotate(Vec3::new(0.0, self.degrees_per_second * dt, 0.0));
        if let Some(marker) = ctx.find("Marker") {
            ctx.transform_of(marker)
                .translate(Vec3::new(0.5 * dt, 0.0, 0.0));
        }
    }
}

export_behaviour!(Spinner);
