//! Pure drop pose calculations (degrees, block units).

pub(crate) fn copies(count: u32) -> u32 {
    match count {
        0 => 0,
        1 => 1,
        2..=16 => 2,
        17..=32 => 3,
        33..=48 => 4,
        _ => 5,
    }
}

/// Stable per-entity heading. Age and render FPS never affect a resting item's orientation.
pub(crate) fn heading(id: u32) -> f32 {
    (id.wrapping_mul(2_654_435_761) % 360) as f32
}

/// A grounded flat item lies face-up; a block keeps its base facing the ground.
/// Airborne drops tumble around their model center, using interpolated game ticks.
pub(crate) fn tilt(age: f32, id: u32, grounded: bool, block: bool) -> f32 {
    if grounded {
        return if block { 0.0 } else { -90.0 };
    }
    if !age.is_finite() {
        return if block { 0.0 } else { -90.0 };
    }
    ((age * 24.0 + heading(id)) % 360.0) - 90.0
}

/// Approximate model center and clearance for the standard ground transforms.
/// Custom resource packs can author different dimensions.
pub(crate) fn center(block: bool, angle: f32) -> (f32, f32) {
    let radians = angle.to_radians();
    let (sin, cos) = radians.sin_cos();
    if block {
        (0.1875, 0.125 * (sin.abs() + cos.abs()) + 0.002)
    } else {
        (0.125, 0.25 * cos.abs() + 0.018 * sin.abs() + 0.002)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resting_is_flat_and_age_independent() {
        assert_eq!(tilt(1.0, 42, true, false), -90.0);
        assert_eq!(tilt(500.0, 42, true, false), -90.0);
        assert_eq!(tilt(500.0, 42, true, true), 0.0);
        assert!(center(false, -90.0).1 < 0.021);
    }
    #[test]
    fn airborne_tumbles_and_clearance_accounts_for_rotation() {
        assert_ne!(tilt(1.0, 42, false, false), tilt(2.0, 42, false, false));
        assert!(center(false, 0.0).1 > 0.25);
        assert!(center(true, 45.0).1 > center(true, 0.0).1);
    }
    #[test]
    fn stack_copies_are_bounded() {
        assert_eq!([0,1,2,16,17,32,33,48,49,u32::MAX].map(copies),
            [0,1,2,2,3,3,4,4,5,5]);
    }
}
