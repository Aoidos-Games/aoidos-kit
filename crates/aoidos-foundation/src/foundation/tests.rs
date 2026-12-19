use super::*;

#[test]
fn world_basis_and_view_rotation_follow_yxz_convention() {
    assert_eq!(UP, Vec3::Y);
    assert_eq!(FORWARD, Vec3::NEG_Z);
    let rotation = view_rotation(std::f32::consts::FRAC_PI_2, 0.0);
    let turned_forward = rotation * FORWARD;
    assert!(turned_forward.abs_diff_eq(-Vec3::X, 1e-6));
    let pitch = view_rotation(0.0, std::f32::consts::FRAC_PI_2);
    assert!((pitch * FORWARD).abs_diff_eq(Vec3::Y, 1e-6));
    let combined = view_rotation(std::f32::consts::FRAC_PI_2, std::f32::consts::FRAC_PI_4);
    let expected = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2)
        * Quat::from_rotation_x(std::f32::consts::FRAC_PI_4);
    assert!((combined * FORWARD).abs_diff_eq(expected * FORWARD, 1e-6));
    assert!(view_rotation(0.0, 0.0).abs_diff_eq(Quat::IDENTITY, 1e-6));
}

#[test]
fn aabb_reports_center_size_and_closed_axis_segment_intersection() {
    let bounds = Aabb::from_center_size(Vec3::new(2.0, -1.0, 4.0), Vec3::new(4.0, 2.0, 6.0));
    assert_eq!(bounds.center(), Vec3::new(2.0, -1.0, 4.0));
    assert_eq!(bounds.size(), Vec3::new(4.0, 2.0, 6.0));
    assert!(bounds.intersects_axis_segment(Vec3::new(0.0, -1.0, 4.0), Vec3::new(1.0, -1.0, 4.0)));
    assert!(bounds.intersects_axis_segment(Vec3::new(4.0, -1.0, 4.0), Vec3::new(5.0, -1.0, 4.0)));
    assert!(!bounds.intersects_axis_segment(Vec3::new(0.0, 2.0, 4.0), Vec3::new(1.0, 2.0, 4.0)));
    assert!(!bounds.intersects_axis_segment(Vec3::new(0.0, -1.0, 8.0), Vec3::new(1.0, -1.0, 8.0)));
    // 反向端点、Z 轴与退化点线段。
    assert!(bounds.intersects_axis_segment(Vec3::new(5.0, -1.0, 4.0), Vec3::new(4.0, -1.0, 4.0)));
    assert!(bounds.intersects_axis_segment(Vec3::new(2.0, -1.0, 8.0), Vec3::new(2.0, -1.0, 7.0)));
    assert!(bounds.intersects_axis_segment(Vec3::new(2.0, -1.0, 4.0), Vec3::new(2.0, -1.0, 4.0)));
    assert!(!bounds.intersects_axis_segment(Vec3::new(2.0, -1.0, 9.0), Vec3::new(2.0, -1.0, 9.0)));
}

#[test]
fn xz_sweep_respects_contact_height_and_solid_edges() {
    let wall = Aabb::from_center_size(Vec3::new(2.0, 1.0, 0.0), Vec3::new(0.2, 2.0, 5.0));
    let half = Vec3::splat(0.25);
    let start = Vec3::new(0.0, 1.0, 0.0);
    let hit = slide_xz(start, half, Vec3::new(4.0, 12.0, 0.0), &[wall]);
    assert_eq!(hit, Vec3::new(1.65, 1.0, 0.0));
    assert_eq!(
        slide_xz(
            Vec3::new(0.0, 3.0, 0.0),
            half,
            Vec3::new(4.0, 0.0, 0.0),
            &[wall]
        )
        .x,
        4.0,
        "motion above the expanded solid should pass"
    );
    assert_eq!(
        slide_xz(
            Vec3::new(0.0, 1.0, 2.75),
            half,
            Vec3::new(4.0, 0.0, 0.0),
            &[wall]
        )
        .x,
        4.0,
        "touching the expanded across-axis edge is not overlap"
    );
    assert_eq!(
        slide_xz(start, half, Vec3::new(-1.0, 0.0, 1.0), &[]),
        Vec3::new(-1.0, 1.0, 1.0)
    );
}

#[test]
fn xz_sweep_stops_at_nearest_wall_and_slides_on_both_axes() {
    let near = Aabb::from_center_size(Vec3::new(2.0, 0.0, 0.0), Vec3::new(0.2, 4.0, 4.0));
    let far = Aabb::from_center_size(Vec3::new(4.0, 0.0, 0.0), Vec3::new(0.2, 4.0, 4.0));
    let half = Vec3::new(0.25, 0.5, 0.25);
    let result = slide_xz(Vec3::ZERO, half, Vec3::new(10.0, 7.0, 1.0), &[far, near]);
    assert_eq!(result, Vec3::new(1.65, 0.0, 1.0));
    assert_eq!(
        slide_xz(
            Vec3::new(5.0, 0.0, 0.0),
            half,
            Vec3::new(-10.0, 0.0, 0.0),
            &[near]
        ),
        Vec3::new(2.35, 0.0, 0.0)
    );
}

#[test]
fn sweeping_hits_thin_wall_and_allows_sliding_along_it() {
    let wall = Aabb::from_center_size(Vec3::new(2.0, 1.0, 0.0), Vec3::new(0.2, 2.0, 5.0));
    let start_m = Vec3::new(0.0, 1.0, 0.0);
    let half_size_m = Vec3::new(0.25, 1.0, 0.25);
    let contact_m = slide_xz(start_m, half_size_m, Vec3::new(5.0, 4.0, -1.0), &[wall]);
    assert!(contact_m.abs_diff_eq(Vec3::new(1.65, 1.0, -1.0), 1e-6));
    assert_eq!(
        slide_xz(contact_m, half_size_m, Vec3::X, &[wall]),
        contact_m
    );
    assert_eq!(
        slide_xz(contact_m, half_size_m, Vec3::NEG_X, &[wall]),
        contact_m - Vec3::X
    );
    // Z 轴碰撞与零位移/仅 Y 位移快速路径。
    let z_wall = Aabb::from_center_size(Vec3::new(0.0, 1.0, 2.0), Vec3::new(5.0, 2.0, 0.2));
    assert!(
        slide_xz(start_m, half_size_m, Vec3::new(0.0, 0.0, 4.0), &[z_wall])
            .abs_diff_eq(Vec3::new(0.0, 1.0, 1.65), 1e-6)
    );
    assert_eq!(
        slide_xz(start_m, half_size_m, Vec3::new(0.0, 3.0, 0.0), &[z_wall]),
        start_m
    );
}
