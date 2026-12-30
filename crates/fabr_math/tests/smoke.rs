use fabr_math::{Quat, Vec3};

#[test]
fn quat_rotates_around_y() {
    let q = Quat::from_rotation_y(core::f32::consts::FRAC_PI_2);
    let v = q * Vec3::X;
    assert!(v.distance(Vec3::NEG_Z) < 1e-5, "{v:?}");
}
